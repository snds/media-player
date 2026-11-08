import { createSignal, For, Match, onCleanup, onMount, Show, Switch, untrack, type JSX } from 'solid-js';
import type { Library, MediaFile, StartPlaybackResult } from '@web/api';
import type { DeviceCaps } from '@web/capabilities';
import { CachedReads, noCache, type CacheStore, type From } from '@web/data';
import type { PlayerAdapter } from '@web/player';
import { StreamDetails, type DSMode } from '@web/ui';
import { connect, fileName, listFiles, listLibraries, mediaRefFor, readScope, sayError, signIn, signOut, start, stopSession } from './server';

/** What the app needs from the outside, so tests can stand in for the browser and the player. */
export interface AppDeps {
  /** The server's origin. The app is served from the server, so in the browser it's the page's own. */
  origin: string;
  fetch?: typeof globalThis.fetch;
  /** This browser's capability report, measured fresh for each start (WEB-014). */
  probe(): Promise<DeviceCaps>;
  /** A player on this element. Its `id` is the engine's name in the report, such as `mse`. */
  createPlayer(video: HTMLVideoElement): PlayerAdapter;
  sleep?: (ms: number) => Promise<void>;
  /** The cache for libraries and files (WEB-011). Without one, every read goes to the network. */
  cache?: Promise<CacheStore>;
}

type Screen =
  | { name: 'sign-in' }
  | { name: 'libraries'; libraries: Library[] }
  | { name: 'files'; library: Library; files: MediaFile[] }
  | { name: 'details'; library: Library; file: MediaFile }
  | { name: 'player'; library: Library; file: MediaFile };

function minutes(ms: number | null | undefined): string {
  if (ms == null) return 'Not known';
  const s = Math.round(ms / 1000);
  return `${Math.floor(s / 60)} min ${s % 60} s`;
}

function streamLine(file: MediaFile, kind: 'video' | 'audio'): string {
  const s = file.streams.find((x) => x.kind === kind);
  if (!s) return kind === 'video' ? 'No picture' : 'No sound';
  const codec = s.codec ?? 'unknown codec';
  if (kind === 'video') return s.width && s.height ? `${codec}, ${s.width} × ${s.height}` : codec;
  return s.channels ? `${codec}, ${s.channels} channels` : codec;
}

/**
 * WEB alpha: sign in, then library list, then a file's details, then play. Plain layouts on the existing
 * tokens: the real screens' look waits for the visual direction (DS-005).
 */
export function App(props: { mode: DSMode; deps: AppDeps }): JSX.Element {
  // Read once: the app talks to one server for as long as it runs.
  const server = untrack(() => connect(props.deps.origin, props.deps.fetch));
  const [screen, setScreen] = createSignal<Screen>({ name: 'sign-in' });
  const [error, setError] = createSignal<string>();
  const [busy, setBusy] = createSignal<string>();
  const cache = untrack(() => props.deps.cache) ?? Promise.resolve(noCache);
  // Cache-first reads for whoever is signed in. Replaced at each sign-in, and forgotten at sign-out.
  let reads: CachedReads | undefined;
  // Counts moves between screens, so a late answer for a screen already left doesn't pull the user back.
  let moves = 0;
  const go = (next: Screen) => {
    moves++;
    setScreen(next);
  };

  /**
   * Shows a list from the cache at once, if it has one, then the server's. `place` makes the screen
   * for a value. Only the move that asked may change the screen.
   */
  const cacheFirst = async <T,>(key: string, fetchFresh: () => Promise<T>, place: (value: T) => Screen) => {
    const move = ++moves;
    const show = (value: T, from: From) => {
      if (move !== moves) return;
      setScreen(place(value));
      if (from === 'cache') setBusy('Showing what was saved. Checking the server for changes…');
    };
    if (!reads) {
      show(await fetchFresh(), 'network');
      return;
    }
    await reads.read(key, fetchFresh, show);
  };

  const run = async (label: string, task: () => Promise<void>) => {
    setError(undefined);
    setBusy(label);
    try {
      await task();
    } catch (e) {
      setError(sayError(e));
    } finally {
      setBusy(undefined);
    }
  };

  const onSignIn = (event: SubmitEvent) => {
    event.preventDefault();
    const form = new FormData(event.currentTarget as HTMLFormElement);
    void run('Signing in…', async () => {
      const tokens = await signIn(server.client, String(form.get('username') ?? ''), String(form.get('password') ?? ''));
      server.setToken(tokens.access_token);
      const [store, scope] = await Promise.all([cache, readScope(server.client)]);
      reads = new CachedReads(store, scope);
      await showLibraries();
    });
  };

  const showLibraries = () =>
    cacheFirst('libraries', () => listLibraries(server.client), (libraries): Screen => ({ name: 'libraries', libraries }));

  const openLibrary = (library: Library) =>
    void run('Loading files…', () =>
      cacheFirst(`files:${library.id}`, () => listFiles(server.client, library.id), (files): Screen => ({ name: 'files', library, files })),
    );

  const backToLibraries = () => void run('Loading libraries…', showLibraries);

  const onSignOut = () =>
    void run('Signing out…', async () => {
      const leaving = reads;
      reads = undefined;
      go({ name: 'sign-in' });
      await signOut(server.client);
      server.setToken(undefined);
      // Nothing of this account stays in the browser.
      await leaving?.forget();
    });

  return (
    <main class="app" data-mode-form={props.mode.form}>
      <Show when={busy()}>
        <p class="app__status" role="status">
          {busy()}
        </p>
      </Show>
      <Show when={error()}>
        <p class="app__error" role="alert">
          {error()}
        </p>
      </Show>
      <Show when={screen().name !== 'sign-in'}>
        <button class="app__back" type="button" onClick={onSignOut}>
          Sign out
        </button>
      </Show>
      <Switch>
        <Match when={screen().name === 'sign-in'}>
          <section class="app__card" aria-labelledby="sign-in-heading">
            <h1 class="app__title" id="sign-in-heading">
              Sign in
            </h1>
            <form class="app__form" onSubmit={onSignIn}>
              <label class="app__field">
                <span>Username</span>
                <input name="username" autocomplete="username" required />
              </label>
              <label class="app__field">
                <span>Password</span>
                <input name="password" type="password" autocomplete="current-password" required />
              </label>
              <button class="app__button" type="submit" disabled={!!busy()}>
                Sign in
              </button>
            </form>
          </section>
        </Match>
        <Match when={screen().name === 'libraries' && (screen() as Extract<Screen, { name: 'libraries' }>)}>
          {(s) => (
            <section class="app__card" aria-labelledby="libraries-heading">
              <h1 class="app__title" id="libraries-heading">
                Libraries
              </h1>
              <Show when={s().libraries.length > 0} fallback={<p class="app__body">This server has no libraries yet.</p>}>
                <ul class="app__list">
                  <For each={s().libraries}>
                    {(library) => (
                      <li>
                        <button class="app__item" type="button" onClick={() => openLibrary(library)}>
                          {library.name}
                        </button>
                      </li>
                    )}
                  </For>
                </ul>
              </Show>
            </section>
          )}
        </Match>
        <Match when={screen().name === 'files' && (screen() as Extract<Screen, { name: 'files' }>)}>
          {(s) => (
            <section class="app__card" aria-labelledby="files-heading">
              <button class="app__back" type="button" onClick={backToLibraries}>
                Back to libraries
              </button>
              <h1 class="app__title" id="files-heading">
                {s().library.name}
              </h1>
              <Show when={s().files.length > 0} fallback={<p class="app__body">No files found here yet.</p>}>
                <ul class="app__list">
                  <For each={s().files}>
                    {(file) => (
                      <li>
                        <button
                          class="app__item"
                          type="button"
                          disabled={file.is_missing || file.probe_status !== 'ok'}
                          onClick={() => go({ name: 'details', library: s().library, file })}
                        >
                          {fileName(file)}
                        </button>
                      </li>
                    )}
                  </For>
                </ul>
              </Show>
            </section>
          )}
        </Match>
        <Match when={screen().name === 'details' && (screen() as Extract<Screen, { name: 'details' }>)}>
          {(s) => (
            <section class="app__card" aria-labelledby="details-heading">
              <button class="app__back" type="button" onClick={() => openLibrary(s().library)}>
                Back to {s().library.name}
              </button>
              <h1 class="app__title" id="details-heading">
                {fileName(s().file)}
              </h1>
              <dl class="app__facts">
                <dt>Length</dt>
                <dd>{minutes(s().file.duration_ms)}</dd>
                <dt>Picture</dt>
                <dd>{streamLine(s().file, 'video')}</dd>
                <dt>Sound</dt>
                <dd>{streamLine(s().file, 'audio')}</dd>
              </dl>
              <button class="app__button" type="button" onClick={() => go({ name: 'player', library: s().library, file: s().file })}>
                Play
              </button>
            </section>
          )}
        </Match>
        <Match when={screen().name === 'player' && (screen() as Extract<Screen, { name: 'player' }>)}>
          {(s) => (
            <Player
              file={s().file}
              deps={props.deps}
              server={server}
              onBack={() => go({ name: 'details', library: s().library, file: s().file })}
            />
          )}
        </Match>
      </Switch>
    </main>
  );
}

function Player(props: {
  file: MediaFile;
  deps: AppDeps;
  server: ReturnType<typeof connect>;
  onBack: () => void;
}): JSX.Element {
  const [result, setResult] = createSignal<StartPlaybackResult>();
  const [status, setStatus] = createSignal('Asking the server how to play this…');
  const [error, setError] = createSignal<string>();
  let player: PlayerAdapter | undefined;
  let stopped = false;
  let video: HTMLVideoElement | undefined;

  const begin = async (video: HTMLVideoElement) => {
    try {
      player = props.deps.createPlayer(video);
      player.subscribe((event) => {
        if (event.type === 'error' && event.error.fatal) setError(`The player stopped: ${event.error.code}.`);
      });
      const caps = await props.deps.probe();
      const started = await start(props.server.client, props.file.id, caps, {
        ...(props.deps.sleep ? { sleep: props.deps.sleep } : {}),
        onWaiting: () => setStatus('The server is still getting ready. Trying again…'),
      });
      if (stopped) {
        if (started.started) void stopSession(props.server.client, started.answer);
        return;
      }
      setResult(started);
      if (!started.started) {
        setStatus('');
        return;
      }
      setStatus('Loading…');
      await player.load(mediaRefFor(started.answer, props.server.origin, player.id, props.server.token()), 0);
      await player.play();
      setStatus('');
    } catch (e) {
      setStatus('');
      setError(sayError(e));
    }
  };

  onMount(() => {
    if (video) void begin(video);
  });
  onCleanup(() => {
    stopped = true;
    player?.stop();
    const r = result();
    if (r?.started) void stopSession(props.server.client, r.answer);
  });

  return (
    <section class="app__card app__player" aria-labelledby="player-heading">
      <button class="app__back" type="button" onClick={() => props.onBack()}>
        Stop and go back
      </button>
      <h1 class="app__title" id="player-heading">
        {fileName(props.file)}
      </h1>
      <video class="app__video" ref={(el) => (video = el)} controls playsinline aria-label={`Playing ${fileName(props.file)}`} />
      <Show when={status()}>
        <p class="app__status" role="status">
          {status()}
        </p>
      </Show>
      <Show when={error()}>
        <p class="app__error" role="alert">
          {error()}
        </p>
      </Show>
      <Show when={result()}>{(r) => <StreamDetails answer={r().answer} />}</Show>
    </section>
  );
}
