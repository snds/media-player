// WEB-072: "Manage libraries", for accounts the server lets manage libraries. Each library with what it
// holds, its folders and what the server found in them, its scan as it runs, and "Scan now". "Add a
// library" opens from here. The list is read when the screen opens, again when the event channel names a
// library it doesn't have (added in another tab, or by another admin) and at once when the channel
// reconnects; scan lines follow `library.scan_progressed` with no polling. The server can't rename, change or
// remove a library yet, so the screen says so instead of offering it. Loaded only when an admin opens it.
import type { ApiClient, Library } from '@web/api';
import { createEffect, createSignal, For, on, onCleanup, onMount, Show, untrack, type JSX } from 'solid-js';
import { detectedLine, foldersCount, isForbidden, readLibraries, sayListError, sayScanError, scanNow, scanStarted, typeName } from './libraries';
import { NotAllowed } from './NotAllowed';

export interface LibrariesProps {
  client: ApiClient;
  /** The scan line for a library, while there is one to show. */
  scanLine: (libraryId: string, name: string) => string | undefined;
  /** Calls `fn` with the library each library event names. Returns a cancel. */
  onLibraryEvent: (fn: (libraryId: string) => void) => () => void;
  /** Changes when the event channel opens again after a gap, so the list is read at once. */
  resync: () => number;
  /** Called with each list read, so the app knows these libraries' names for its scan lines. */
  onListed?: (libraries: Library[]) => void;
  onAdd: () => void;
  onBack: () => void;
}

/** An element ID from a server ID, keeping only characters safe in an ID. */
const domId = (prefix: string, id: string) => `${prefix}-${id.replace(/[^\w-]/g, '_')}`;

export function LibrariesScreen(props: LibrariesProps): JSX.Element {
  // Read once: the screen talks to one server for as long as it's open.
  const { client, onLibraryEvent, onListed } = untrack(() => ({ client: props.client, onLibraryEvent: props.onLibraryEvent, onListed: props.onListed }));
  const [libraries, setLibraries] = createSignal<Library[]>();
  const [trouble, setTrouble] = createSignal<string>();
  const [denied, setDenied] = createSignal(false);
  // The last thing that happened, said politely.
  const [said, setSaid] = createSignal('');
  // Why "Scan now" didn't start, by library, shown beside that library's button.
  const [scanErrors, setScanErrors] = createSignal<ReadonlyMap<string, string>>(new Map());
  // Libraries whose "Scan now" is on its way to the server.
  const [starting, setStarting] = createSignal<ReadonlySet<string>>(new Set());
  let heading: HTMLHeadingElement | undefined;
  let stopped = false;
  let reading = false;
  let again = false;
  // The list as last read, for the event handler.
  let listed: Library[] | undefined;

  /** Reads the whole list. Asked again while a read is under way, it reads once more after it. */
  const load = async () => {
    if (stopped) return;
    if (reading) {
      again = true;
      return;
    }
    reading = true;
    try {
      const fresh = await readLibraries(client);
      if (stopped) return;
      setTrouble(undefined);
      onListed?.(fresh);
      listed = fresh;
      setLibraries(fresh);
    } catch (error) {
      if (stopped) return;
      if (isForbidden(error)) setDenied(true);
      else setTrouble(sayListError(error));
    } finally {
      reading = false;
      if (again && !stopped) {
        again = false;
        void load();
      }
    }
  };

  onMount(() => {
    heading?.focus();
    void load();
  });
  // A library this list doesn't have: someone added it elsewhere, so the list is read again.
  const cancelEar = onLibraryEvent((libraryId) => {
    if (listed && !listed.some((l) => l.id === libraryId)) void load();
  });
  createEffect(on(() => props.resync(), () => void load(), { defer: true }));
  onCleanup(() => {
    stopped = true;
    cancelEar();
  });

  const setIn = <T,>(map: ReadonlyMap<string, T>, id: string, value: T | undefined) => {
    const next = new Map(map);
    if (value === undefined) next.delete(id);
    else next.set(id, value);
    return next;
  };

  const onScan = (library: Library) => {
    if (starting().has(library.id)) return;
    setScanErrors((all) => setIn(all, library.id, undefined));
    setStarting((all) => new Set(all).add(library.id));
    void scanNow(client, library.id)
      .then(() => setSaid(scanStarted(library.name)))
      .catch((error: unknown) => {
        if (isForbidden(error)) setDenied(true);
        else setScanErrors((all) => setIn(all, library.id, sayScanError(error)));
      })
      .finally(() =>
        setStarting((all) => {
          const next = new Set(all);
          next.delete(library.id);
          return next;
        }),
      );
  };

  return (
    <Show when={!denied()} fallback={<NotAllowed onBack={() => props.onBack()} />}>
      <section class="app__card" aria-labelledby="libraries-heading">
        <button class="app__back" type="button" onClick={() => props.onBack()}>
          Back to Home
        </button>
        <h1 class="app__title" id="libraries-heading" tabindex="-1" ref={(el) => (heading = el)}>
          Manage libraries
        </h1>
        <p class="app__body">Each library's folders, and what the server found in them. Scan now looks for new and changed files, and notes files that are gone.</p>
        <div class="app__actions">
          <button class="app__button" type="button" onClick={() => props.onAdd()}>
            Add a library
          </button>
        </div>
        <p class="app__card-note">Renaming a library, changing its folders or type, and removing it can't be done from here yet: the server doesn't offer them.</p>
        <p class="app__status" role="status">
          {said()}
        </p>
        <Show when={trouble()}>
          <p class="app__error" role="alert">
            {trouble()}
          </p>
          <button class="app__back" type="button" onClick={() => void load()}>
            Try again
          </button>
        </Show>
        <Show when={libraries()} fallback={<Show when={!trouble()}><p class="app__status">Loading the libraries…</p></Show>}>
          {(list) => (
            <Show when={list().length > 0} fallback={<p class="app__body">No libraries yet. Add one, and its films and shows appear on Home as the server finds them.</p>}>
              <ul class="app__requests" aria-label="Your libraries">
                <For each={list()}>
                  {(library) => {
                    const lineId = domId('library-scan', library.id);
                    const errorId = domId('library-scan-error', library.id);
                    const line = () => props.scanLine(library.id, library.name);
                    const error = () => scanErrors().get(library.id);
                    return (
                      <li class="app__request" aria-labelledby={domId('library-name', library.id)}>
                        <h2 class="app__heading app__request-name" id={domId('library-name', library.id)}>
                          {library.name}
                        </h2>
                        <p class="app__body">
                          {typeName(library.content_type)} · {foldersCount(library.folders.length)}
                        </p>
                        <Show when={library.folders.length > 0}>
                          <ul class="app__list" aria-label={`Folders of ${library.name}`}>
                            <For each={library.folders}>
                              {(folder) => (
                                <li>
                                  <p class="app__body app__request-name">{folder.path}</p>
                                  <p class="app__card-note">{detectedLine(folder)}</p>
                                </li>
                              )}
                            </For>
                          </ul>
                        </Show>
                        {/* Polite: the scan's progress, as the event channel reports it. */}
                        <p class="app__body" id={lineId} aria-live="polite">
                          {line() ?? ''}
                        </p>
                        <Show when={error()}>
                          <p class="app__error" id={errorId} role="alert">
                            {error()}
                          </p>
                        </Show>
                        <div class="app__actions">
                          <button
                            class="app__back"
                            type="button"
                            aria-label={`Scan ${library.name} now`}
                            aria-describedby={error() ? `${lineId} ${errorId}` : lineId}
                            disabled={starting().has(library.id)}
                            onClick={() => onScan(library)}
                          >
                            Scan now
                          </button>
                        </div>
                      </li>
                    );
                  }}
                </For>
              </ul>
            </Show>
          )}
        </Show>
      </section>
    </Show>
  );
}
