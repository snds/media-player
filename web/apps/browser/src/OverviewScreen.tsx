// WEB-076: the admin overview (J12, plans/03 §5.3). Who is playing what on which device, whether the server
// sends the file as it is or converts it, the conversions running, and how full the segment space is. The
// list is read again every 2 seconds: the event channel (WEB-012) says nothing about playback sessions yet,
// so it can only ask for a read at once when it reconnects (`resync`). Loaded only when an admin opens it.
import { ApiProblem, type ApiClient } from '@web/api';
import { createEffect, createSignal, For, on, onCleanup, onMount, Show, untrack, type JSX } from 'solid-js';
import { cacheUse, NameBook, OVERVIEW_POLL_MS, readSessions, sessionRow, summaryLine, type SessionsNow } from './admin';
import { NotAllowed } from './NotAllowed';

export interface OverviewProps {
  client: ApiClient;
  setTimer: (fn: () => void, ms: number) => () => void;
  now: () => number;
  /** Changes when the event channel opens again after a gap, so the list is read at once. */
  resync: () => number;
  onBack: () => void;
}

/** A clock time for "Updated at", in the reader's own format. */
const clock = (ms: number) => new Date(ms).toLocaleTimeString();

export function OverviewScreen(props: OverviewProps): JSX.Element {
  // Read once: the screen talks to one server, with one clock, for as long as it's open.
  const { client, now: clockNow, setTimer } = untrack(() => ({ client: props.client, now: props.now, setTimer: props.setTimer }));
  const names = new NameBook(client, clockNow);
  const [now, setNow] = createSignal<SessionsNow>();
  const [readAt, setReadAt] = createSignal<number>();
  // Bumped when the book learns a name, so the rows show it without waiting for the next read.
  const [namesSeen, setNamesSeen] = createSignal(0);
  const [trouble, setTrouble] = createSignal<string>();
  const [denied, setDenied] = createSignal(false);
  let stopped = false;
  let reading = false;
  let cancelNext: (() => void) | undefined;

  /** One read, then the next one 2 seconds after it ends, so reads never overlap on a slow server. */
  const tick = async () => {
    cancelNext?.();
    cancelNext = undefined;
    if (stopped || reading) return;
    reading = true;
    try {
      const fresh = await readSessions(client);
      if (stopped) return;
      setNow(fresh);
      setReadAt(clockNow());
      setTrouble(undefined);
      void names.fill(fresh.sessions).then((added) => {
        if (added && !stopped) setNamesSeen((n) => n + 1);
      });
    } catch (error) {
      if (stopped) return;
      // The server took the right away (or never gave it): the normal not-allowed screen, and no more reads.
      if (error instanceof ApiProblem && error.status === 403) {
        setDenied(true);
        stopped = true;
        return;
      }
      setTrouble("Couldn't read the sessions from the server. Trying again every 2 seconds.");
    } finally {
      reading = false;
      if (!stopped) cancelNext = setTimer(() => void tick(), OVERVIEW_POLL_MS);
    }
  };

  onMount(() => void tick());
  createEffect(on(() => props.resync(), () => void tick(), { defer: true }));
  onCleanup(() => {
    stopped = true;
    cancelNext?.();
  });

  const rows = () => {
    namesSeen();
    const at = readAt() ?? clockNow();
    return (now()?.sessions ?? []).map((s) => sessionRow(s, names, at));
  };
  const converting = () => rows().filter((r) => r.how === 'Converting');

  return (
    <Show when={!denied()} fallback={<NotAllowed onBack={props.onBack} />}>
      <section class="app__card" aria-labelledby="overview-heading">
        <button class="app__back" type="button" onClick={() => props.onBack()}>
          Back to Home
        </button>
        <h1 class="app__title" id="overview-heading">
          Server overview
        </h1>
        {/* Announced only when it changes, which is when someone starts or stops, not at every read. */}
        <p class="app__body" role="status">
          {now() ? summaryLine(now()!.sessions) : 'Reading the sessions…'}
        </p>
        <Show when={trouble()}>
          <p class="app__error" role="alert">
            {trouble()}
          </p>
        </Show>

        <section class="app__section" aria-labelledby="overview-playing">
          <h2 class="app__heading" id="overview-playing">
            Playing now
          </h2>
          <Show when={rows().length > 0} fallback={<p class="app__body">{now() ? 'Nobody is playing anything.' : ''}</p>}>
            <div class="app__table-scroll">
              <table class="app__table">
                <caption class="app__visually-hidden">Playback sessions running now</caption>
                <thead>
                  <tr>
                    <th scope="col">Who</th>
                    <th scope="col">What</th>
                    <th scope="col">Device</th>
                    <th scope="col">How</th>
                    <th scope="col">Playing for</th>
                  </tr>
                </thead>
                <tbody>
                  <For each={rows()}>
                    {(row) => (
                      <tr>
                        <th scope="row">{row.who}</th>
                        <td>{row.what}</td>
                        <td>{row.device}</td>
                        <td>{row.how}</td>
                        <td>{row.playingFor}</td>
                      </tr>
                    )}
                  </For>
                </tbody>
              </table>
            </div>
          </Show>
          <p class="app__card-note">How far into each title someone is isn't reported by the server yet.</p>
        </section>

        <section class="app__section" aria-labelledby="overview-converting">
          <h2 class="app__heading" id="overview-converting">
            Conversions
          </h2>
          <Show when={converting().length > 0} fallback={<p class="app__body">{now() ? 'The server is converting nothing.' : ''}</p>}>
            <ul class="app__list" aria-labelledby="overview-converting">
              <For each={converting()}>
                {(row) => (
                  <li class="app__body">
                    {row.what} for {row.who} on {row.device}, for {row.playingFor}
                  </li>
                )}
              </For>
            </ul>
          </Show>
        </section>

        <section class="app__section" aria-labelledby="overview-segments">
          <h2 class="app__heading" id="overview-segments">
            Segment space
          </h2>
          <Show
            when={now()?.cache}
            fallback={<p class="app__body">{now() ? "This server can't convert video, so it keeps no segments." : ''}</p>}
          >
            {(cache) => (
              <>
                <meter class="app__meter" min={0} max={100} value={cacheUse(cache()).percent} aria-labelledby="overview-segments" />
                <p class="app__body">{cacheUse(cache()).line}</p>
              </>
            )}
          </Show>
        </section>

        <section class="app__section" aria-labelledby="overview-load">
          <h2 class="app__heading" id="overview-load">
            Processor and graphics
          </h2>
          <p class="app__body">The server doesn't report processor or graphics use yet.</p>
        </section>

        <Show when={readAt()}>{(at) => <p class="app__card-note">Updated at {clock(at())}. Reads again every 2 seconds.</p>}</Show>
      </section>
    </Show>
  );
}
