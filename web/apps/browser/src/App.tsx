import { createSignal, For, Match, onCleanup, onMount, Show, Switch, untrack, type JSX } from 'solid-js';
import type { Library, MediaFile, StartPlaybackResult } from '@web/api';
import type { DeviceCaps } from '@web/capabilities';
import { CachedReads, noCache, type CacheStore, type From } from '@web/data';
import type { PlayerAdapter } from '@web/player';
import { StreamDetails, type DSMode } from '@web/ui';
import type { CacheScope } from '@web/data';
import { fileName, listFiles, listLibraries, mediaRefFor, readScope, sayError, start, stopSession } from './server';
import { SessionKeeper, type EndReason, type LocksLike, type StorageLike } from './session';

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
  /**
   * This tab's sessionStorage, only so an old copy of a refresh token saved there before the cookie can
   * be deleted. Nothing about the sign-in is kept in it now.
   */
  storage?: StorageLike | undefined;
  /** navigator.locks, so two tabs never swap the shared sign-in cookie at the same moment. */
  locks?: LocksLike | undefined;
  now?: () => number;
  setTimer?: (fn: () => void, ms: number) => () => void;
}

/** What the sign-in form says when a sign-in ended by itself. */
export function endedMessage(reason: EndReason): string {
  return reason === 'revoked'
    ? 'This browser was signed out, perhaps from another device. Sign in again.'
    : 'Your sign-in has run out. Sign in again.';
}

type Screen =
  | { name: 'sign-in' }
  | { name: 'restoring' }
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
  const deps = untrack(() => props.deps);
  const server = new SessionKeeper({
    origin: deps.origin,
    fetch: deps.fetch,
    storage: deps.storage,
    locks: deps.locks,
    now: deps.now,
    setTimer: deps.setTimer,
    onEnded: (reason, scope) => ended(reason, scope),
  });
  // Whether this browser is signed in lives in a cookie script can't read, so every start asks the server.
  const [screen, setScreen] = createSignal<Screen>({ name: 'restoring' });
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
      // A sign-in that ended mid-task has already said so on the form; the failed call adds nothing.
      if (!(screen().name === 'sign-in' && endedNow)) setError(sayError(e));
    } finally {
      setBusy(undefined);
    }
  };

  // Set while the form shows why a sign-in ended, so that message stays until the next action.
  let endedNow = false;

  /**
   * Deletes a scope's saved answers when no CachedReads holds it. With no scope, as when a reload finds
   * the sign-in ended and nobody knows whose it was, every saved answer goes.
   */
  const forgetScope = async (scope: CacheScope | undefined) => {
    if (scope) await new CachedReads(await cache, scope).forget();
    else await (await cache).clearAll();
  };

  /** The device was revoked, or its refresh token stopped working: back to the form, cache deleted. */
  const ended = (reason: EndReason, scope: CacheScope | undefined) => {
    const leaving = reads;
    reads = undefined;
    go({ name: 'sign-in' });
    endedNow = true;
    setError(endedMessage(reason));
    void (leaving ? leaving.forget() : forgetScope(scope));
  };

  /**
   * Cache-first reads for this sign-in. The scope saved with the sign-in is kept when the server's answer
   * names the same profile, so a reload or a refresh reads the same cache without asking again.
   */
  const startReads = async (profileId: string) => {
    const saved = server.scope;
    const scope = saved && saved.profileId === profileId ? saved : await readScope(server.client);
    server.setScope(scope);
    reads = new CachedReads(await cache, scope);
  };

  const onSignIn = (event: SubmitEvent) => {
    event.preventDefault();
    endedNow = false;
    const form = new FormData(event.currentTarget as HTMLFormElement);
    void run('Signing in…', async () => {
      const tokens = await server.signIn(String(form.get('username') ?? ''), String(form.get('password') ?? ''), form.get('shared') === 'on');
      await startReads(tokens.profile_id);
      await showLibraries();
    });
  };

  /** At start, and after a reload: picks up this browser's sign-in from its cookie, or shows the form. */
  const restore = () =>
    void run('Checking your sign-in…', async () => {
      const outcome = await server.resume();
      if (outcome.result === 'none') {
        go({ name: 'sign-in' });
        return;
      }
      if (outcome.result === 'ended') {
        ended(outcome.reason, undefined);
        return;
      }
      await startReads(outcome.tokens.profile_id);
      await showLibraries();
    });

  onMount(() => {
    if (untrack(screen).name === 'restoring') restore();
  });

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
      // Revokes this device on the server, and forgets the tokens here.
      await server.signOut();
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
      <Show when={screen().name !== 'sign-in' && screen().name !== 'restoring'}>
        <button class="app__back" type="button" onClick={onSignOut}>
          Sign out
        </button>
      </Show>
      <Switch>
        <Match when={screen().name === 'restoring'}>
          <section class="app__card" aria-labelledby="restoring-heading">
            <h1 class="app__title" id="restoring-heading">
              Checking your sign-in
            </h1>
            <Show when={!busy()}>
              <button class="app__button" type="button" onClick={restore}>
                Try again
              </button>
            </Show>
          </section>
        </Match>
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
              <label class="app__check">
                <input name="shared" type="checkbox" />
                <span>This is a shared computer</span>
              </label>
              <p class="app__body">On a shared computer, you're signed out when the browser closes.</p>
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
  server: SessionKeeper;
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
      // The keeper, not its current token: the header follows each refresh during the film.
      const keeper = props.server;
      await player.load(mediaRefFor(started.answer, keeper.origin, player.id, keeper.token.bind(keeper)), 0);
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
