// SRV-048 on the web: the server health card on the admin overview, for an account that manages the server.
// Its first check is file watching. Calm when nothing needs doing; plain but not alarming when Linux's limit
// is low; prominent, with the fix laid out to copy, when Linux refused to watch a folder. The fix's words are
// the server's. It reads the route once when shown, again when `server.health_changed` says a status
// changed, and again when the event channel comes back after a gap, so it follows the server with no
// reload. A change is applied in place (a store reconciled field by field), so it never moves focus; only
// when the fix goes away with focus in it does focus go to the card's heading, rather than to nowhere.
import { ApiProblem, type ApiClient } from '@web/api';
import { Button } from '@web/ui/button';
import { Status } from '@web/ui/feedback';
import { createEffect, createMemo, createSignal, For, on, onCleanup, onMount, Show, untrack, type JSX } from 'solid-js';
import { createStore, reconcile } from 'solid-js/store';
import './health.css';
import { readHealth, watchingView, type FileWatching } from './health';
import type { LiveEvent } from './live-events';

export type HealthEvent = Extract<LiveEvent, { type: 'server.health_changed' }>;

export interface HealthCardProps {
  client: ApiClient;
  /** Calls `fn` with each `server.health_changed` event. Returns a cancel. */
  onHealthEvent: (fn: (event: HealthEvent) => void) => () => void;
  /** Changes when the event channel opens again after a gap, so the checks are read at once. */
  resync: () => number;
  /** Puts text on the clipboard. The browser's own by default. */
  copy?: ((text: string) => Promise<void>) | undefined;
}

const browserCopy = (text: string): Promise<void> => {
  const clipboard = globalThis.navigator?.clipboard;
  return clipboard ? clipboard.writeText(text) : Promise.reject(new Error('No clipboard'));
};

/** A block of text to copy, with its button and a polite word once copied. */
function CopyBlock(props: { label: string; buttonLabel: string; text: string; copy: (text: string) => Promise<void>; id: string }): JSX.Element {
  const [said, setSaid] = createSignal('');
  const press = () => {
    setSaid('');
    props.copy(props.text).then(
      () => setSaid('Copied.'),
      () => setSaid("Couldn't copy. Select the text and copy it instead."),
    );
  };
  return (
    <div class="app__copy">
      <p class="app__copy-label" id={`${props.id}-label`}>
        {props.label}
      </p>
      <pre class="app__copy-text" aria-labelledby={`${props.id}-label`}>
        <code>{props.text}</code>
      </pre>
      <div class="app__copy-row">
        <Button onClick={press}>{props.buttonLabel}</Button>
        <Status class="app__card-note">{said()}</Status>
      </div>
    </div>
  );
}

export function HealthCard(props: HealthCardProps): JSX.Element {
  const { client, copy } = untrack(() => ({ client: props.client, copy: props.copy ?? browserCopy }));
  const [state, setState] = createStore<{ watching?: FileWatching }>({});
  const [trouble, setTrouble] = createSignal<string>();
  const [denied, setDenied] = createSignal(false);
  const view = createMemo(() => (state.watching ? watchingView(state.watching) : undefined));
  let heading: HTMLHeadingElement | undefined;
  let fixBox: HTMLDivElement | undefined;
  let stopped = false;
  let reading = false;
  let again = false;

  /** One read of every check. Asked again while one is under way, it reads once more after it. */
  const read = async () => {
    if (stopped) return;
    if (reading) {
      again = true;
      return;
    }
    reading = true;
    try {
      const fresh = await readHealth(client);
      if (stopped) return;
      // Focus in the fix, and the fix about to go: it goes to the heading instead of to nowhere.
      const focusInFix = !!fixBox && fixBox.contains(document.activeElement);
      setState('watching', reconcile(fresh.file_watching));
      setTrouble(undefined);
      if (focusInFix && !fixBox?.isConnected) heading?.focus();
    } catch (error) {
      if (stopped) return;
      // The server says this account may not read them after all: no card, and no more reads.
      if (error instanceof ApiProblem && error.status === 403) {
        setDenied(true);
        stopped = true;
        return;
      }
      setTrouble("Couldn't read the server's health checks.");
    } finally {
      reading = false;
    }
    if (again) {
      again = false;
      void read();
    }
  };

  onMount(() => void read());
  const stopListening = untrack(() => props.onHealthEvent(() => void read()));
  createEffect(on(() => props.resync(), () => void read(), { defer: true }));
  onCleanup(() => {
    stopped = true;
    stopListening();
  });

  return (
    <Show when={!denied()}>
      <section class="app__section app__health" data-tone={view()?.tone ?? 'calm'} aria-labelledby="health-watching">
        <h2 class="app__heading" id="health-watching" tabindex="-1" ref={(el) => (heading = el)}>
          File watching
        </h2>
        {/* Kept on the page, so a change of status is said politely when its words change. */}
        <Status class="app__body">
          <Show when={view()} fallback="Reading the server's health checks…">
            {(v) => (
              <>
                <strong class="app__health-state">{v().state}.</strong> {v().summary}
              </>
            )}
          </Show>
        </Status>
        <Show when={view()?.numbers}>{(line) => <p class="app__card-note">{line()}</p>}</Show>
        <Show when={trouble()}>
          {(words) => (
            <div class="app__copy-row">
              <p class="app__error" role="alert">
                {words()}
              </p>
              <Button onClick={() => void read()}>Try again</Button>
            </div>
          )}
        </Show>
        <Show when={view()?.fix}>
          {(fix) => (
            <div class="app__health-fix" ref={(el) => (fixBox = el)}>
              <h3 class="app__health-fix-title">{fix().onHost ? 'How to fix it, on the host' : 'How to fix it'}</h3>
              <ol class="app__health-steps">
                <For each={fix().steps}>{(step) => <li>{step}</li>}</For>
              </ol>
              <CopyBlock
                id="health-file"
                label={`The text for ${fix().filePath}`}
                buttonLabel="Copy the file's text"
                text={fix().fileText}
                copy={copy}
              />
              <CopyBlock id="health-apply" label="The command that applies it now" buttonLabel="Copy the command" text={fix().applyCommand} copy={copy} />
            </div>
          )}
        </Show>
      </section>
    </Show>
  );
}
