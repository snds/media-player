// WEB-072: the "Folder on the server" field, with a browser of the server's folders under it, for Add a
// library and Add a folder. The path can always be typed. "Browse the server's folders" opens a list of
// what `GET /api/v1/admin/folders` returns, and nothing else: the starting places first, then the folders
// inside whichever one is opened. The list is one tab stop; the arrow keys, Home and End move along it,
// and Enter or Space opens a folder. "Use this folder" puts the open folder's path in the field. Only the
// screens that change libraries use it, so it's fetched with them, never in the first download.
import type { ApiClient } from '@web/api';
import { Button } from '@web/ui/button';
import { Status } from '@web/ui/feedback';
import { TextField } from '@web/ui/field';
import { createSignal, For, Show, untrack, type JSX } from 'solid-js';
import { browseFolders, inUseNote, placeName, sayBrowseError, upLabel, type FolderList } from './folder-browser';

export interface FolderFieldProps {
  client: ApiClient;
  /** The input's ID; the browser's parts get IDs from it. */
  id: string;
  /** The input's name in its form. */
  name: string;
  hint: JSX.Element;
  error?: string | undefined;
  ref?: (el: HTMLInputElement) => void;
  /** A library's name by its ID, for the note beside a folder that's already in one. */
  libraryName?: (id: string) => string | undefined;
}

export function FolderField(props: FolderFieldProps): JSX.Element {
  const client = untrack(() => props.client);
  const id = untrack(() => props.id);
  const [open, setOpen] = createSignal(false);
  const [list, setList] = createSignal<FolderList>();
  const [loading, setLoading] = createSignal(false);
  const [trouble, setTrouble] = createSignal<string>();
  const [said, setSaid] = createSignal('');
  // The folder in the list that takes Tab: the one last moved to.
  const [current, setCurrent] = createSignal(0);
  let input: HTMLInputElement | undefined;
  let place: HTMLParagraphElement | undefined;
  let rows: HTMLUListElement | undefined;
  // Only the answer to the newest request is shown.
  let asked = 0;

  const buttons = () => (rows?.isConnected ? [...rows.querySelectorAll<HTMLButtonElement>('button')] : []);

  /** Lists `path`, or the starting places, and moves focus to its first folder (or where it is, if none). */
  const go = async (path: string | undefined) => {
    const n = ++asked;
    setLoading(true);
    setTrouble(undefined);
    try {
      const fresh = await browseFolders(client, path);
      if (n !== asked) return;
      setList(fresh);
      setCurrent(0);
      const count = fresh.folders.length;
      setSaid(`${placeName(fresh)}: ${count === 0 ? 'no folders' : count === 1 ? '1 folder' : `${count.toLocaleString('en')} folders`}.`);
      (buttons()[0] ?? place)?.focus();
    } catch (error) {
      if (n !== asked) return;
      setTrouble(sayBrowseError(error));
    } finally {
      if (n === asked) setLoading(false);
    }
  };

  const toggle = () => {
    if (open()) {
      setOpen(false);
      asked++;
      setLoading(false);
      return;
    }
    setOpen(true);
    setList(undefined);
    void go(undefined);
  };

  /** Puts a path in the field, as if typed, closes the browser and goes back to the field. */
  const use = (path: string) => {
    if (input) {
      input.value = path;
      input.dispatchEvent(new Event('input', { bubbles: true }));
    }
    setOpen(false);
    asked++;
    setSaid(`Chose ${path}.`);
    input?.focus();
  };

  const onKeyDown = (event: KeyboardEvent, index: number) => {
    const all = buttons();
    let next: number | undefined;
    if (event.key === 'ArrowDown') next = Math.min(all.length - 1, index + 1);
    else if (event.key === 'ArrowUp') next = Math.max(0, index - 1);
    else if (event.key === 'Home') next = 0;
    else if (event.key === 'End') next = all.length - 1;
    if (next === undefined) return;
    event.preventDefault();
    setCurrent(next);
    all[next]?.focus();
  };

  const placeId = `${id}-browser-place`;
  return (
    <div class="app__folder-field">
      <TextField
        label="Folder on the server"
        hint={props.hint}
        error={props.error}
        id={id}
        name={props.name}
        autocomplete="off"
        autocapitalize="off"
        autocorrect="off"
        spellcheck={false}
        ref={(el: HTMLInputElement) => {
          input = el;
          props.ref?.(el);
        }}
      />
      <Button aria-expanded={open() ? 'true' : 'false'} aria-controls={`${id}-browser`} onClick={toggle}>
        {open() ? "Close the server's folders" : "Browse the server's folders"}
      </Button>
      <Status visuallyHidden>{loading() ? 'Reading the folders…' : said()}</Status>
      <Show when={open()}>
        <div class="app__folder-browser" id={`${id}-browser`} role="group" aria-labelledby={placeId}>
          <p class="app__body app__request-name" id={placeId} tabindex="-1" ref={(el) => (place = el)}>
            {list() ? placeName(list()!) : "The server's folders"}
          </p>
          <Show when={trouble()}>
            <p class="app__error" role="alert">
              {trouble()}
            </p>
          </Show>
          <Show when={list()}>
            {(shown) => (
              <>
                <div class="app__actions">
                  <Show when={upLabel(shown())}>
                    {(label) => <Button onClick={() => void go(shown().parent ?? undefined)}>{label()}</Button>}
                  </Show>
                  <Show when={shown().path}>
                    {(path) => (
                      <Button variant="primary" aria-label={`Use ${path()}`} onClick={() => use(path())}>
                        Use this folder
                      </Button>
                    )}
                  </Show>
                </div>
                <Show
                  when={shown().folders.length > 0}
                  fallback={<p class="app__card-note">{shown().path ? 'No folders in here.' : 'The server has no starting places to show. Type the path instead.'}</p>}
                >
                  <ul class="app__list" aria-label={`Folders in ${placeName(shown())}`} ref={(el) => (rows = el)}>
                    <For each={shown().folders}>
                      {(folder, index) => {
                        const note = inUseNote(folder, (libraryId) => props.libraryName?.(libraryId));
                        const noteId = () => `${id}-browser-note-${index()}`;
                        return (
                          <li class="app__folder-row">
                            <Button
                              class="app__folder"
                              tabindex={index() === current() ? 0 : -1}
                              aria-describedby={note ? noteId() : undefined}
                              onFocus={() => setCurrent(index())}
                              onKeyDown={(event: KeyboardEvent) => onKeyDown(event, index())}
                              onClick={() => void go(folder.path)}
                            >
                              {folder.name}
                            </Button>
                            <Show when={note}>
                              <span class="app__card-note" id={noteId()}>
                                {note}
                              </span>
                            </Show>
                          </li>
                        );
                      }}
                    </For>
                  </ul>
                </Show>
                <Show when={shown().truncated}>
                  <p class="app__card-note">There are more than 2,000 folders here, and only the first are listed. Type the path instead.</p>
                </Show>
              </>
            )}
          </Show>
        </div>
      </Show>
    </div>
  );
}
