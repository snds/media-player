// WEB-072: "Manage libraries", for accounts the server lets manage libraries. Each library with what it
// holds, how many films and shows, its newest scan, its folders and what the server found in them, its scan
// as it runs, and "Scan now". A library can be renamed or given another type, given a folder (typed, or
// picked from the server's folders) or relieved of one, and deleted; each opens a dialog (WEB-018), and the
// ones that can't be undone ask first, with Cancel focused. "Add a library" opens from here. The list is
// read when the screen opens, when the event channel says a library changed (`library.changed`), gained or
// lost items (`library.items_changed`) or finished a scan, when it names a library this list doesn't have,
// and at once when the channel reconnects; scan lines follow `library.scan_progressed` with no polling.
// Loaded only when an admin opens it.
import type { ApiClient, Library } from '@web/api';
import { Button } from '@web/ui/button';
import { Dialog } from '@web/ui/dialog';
import { Status } from '@web/ui/feedback';
import { Select, TextField } from '@web/ui/field';
import { createEffect, createSignal, For, on, onCleanup, onMount, Show, untrack, type JSX } from 'solid-js';
import { createStore, reconcile, unwrap } from 'solid-js/store';
import { CONTENT_CHOICES, type ContentType } from './add-library';
import { FolderField } from './FolderField';
import {
  addFolder,
  checkName,
  DELETE_GOES,
  DELETE_KEPT,
  deleteLibrary,
  detectedLine,
  foldersCount,
  isForbidden,
  itemCountLine,
  lastScanLine,
  readLibraries,
  removeFolder,
  sayAddFolderError,
  sayDeleteError,
  sayEditError,
  sayListError,
  sayRemoveFolderError,
  sayScanError,
  scanNow,
  scanStarted,
  TAKE_OUT_NOTE,
  TYPE_CHANGE_NOTE,
  typeName,
  updateLibrary,
  type LibraryFolder,
  type LibraryNote,
} from './libraries';
import { NotAllowed } from './NotAllowed';

export interface LibrariesProps {
  client: ApiClient;
  /** The scan line for a library, while there is one to show. */
  scanLine: (libraryId: string, name: string) => string | undefined;
  /** Calls `fn` with each library event. Returns a cancel. */
  onLibraryEvent: (fn: (note: LibraryNote) => void) => () => void;
  /** Changes when the event channel opens again after a gap, so the list is read at once. */
  resync: () => number;
  /** Called with each list read, so the app knows these libraries' names for its scan lines. */
  onListed?: (libraries: Library[]) => void;
  onAdd: () => void;
  onBack: () => void;
  /** The time now, in milliseconds since 1970, for "5 min ago". */
  now?: () => number;
}

/** The dialog open now, and the library (and folder) it's about. */
type Open =
  | { kind: 'edit'; library: Library }
  | { kind: 'add-folder'; library: Library }
  | { kind: 'take-out'; library: Library; folder: LibraryFolder }
  | { kind: 'delete'; library: Library };

/** What a dialog says went wrong, by field, or for the whole dialog. */
interface DialogErrors {
  name?: string | undefined;
  folder?: string | undefined;
  form?: string | undefined;
}

/** An element ID from a server ID, keeping only characters safe in an ID. */
const domId = (prefix: string, id: string) => `${prefix}-${id.replace(/[^\w-]/g, '_')}`;

/** The types a library can be given. "Not worked out" is a detection result, not a choice. */
const TYPE_CHOICES = CONTENT_CHOICES.filter((c): c is { value: ContentType; label: string } => c.value !== '');

export function LibrariesScreen(props: LibrariesProps): JSX.Element {
  // Read once: the screen talks to one server for as long as it's open.
  const { client, onLibraryEvent, onListed } = untrack(() => ({ client: props.client, onLibraryEvent: props.onLibraryEvent, onListed: props.onListed }));
  const now = () => props.now?.() ?? Date.now();
  // Kept in a store and reconciled by ID, so a fresh read changes only what changed: the row with focus in it
  // stays on the page.
  const [store, setStore] = createStore<{ list?: Library[] }>({});
  const [trouble, setTrouble] = createSignal<string>();
  const [denied, setDenied] = createSignal(false);
  // The last thing that happened, said politely.
  const [said, setSaid] = createSignal('');
  // Why "Scan now" didn't start, by library, shown beside that library's button.
  const [scanErrors, setScanErrors] = createSignal<ReadonlyMap<string, string>>(new Map());
  // Libraries whose "Scan now" is on its way to the server.
  const [starting, setStarting] = createSignal<ReadonlySet<string>>(new Set());
  const [dialog, setDialog] = createSignal<Open>();
  const [dialogErrors, setDialogErrors] = createSignal<DialogErrors>({});
  const [working, setWorking] = createSignal(false);
  // In the rename dialog: whether the type chosen differs from the library's, so Save says it rescans.
  const [typeChanged, setTypeChanged] = createSignal(false);
  let heading: HTMLHeadingElement | undefined;
  let nameField: HTMLInputElement | undefined;
  let folderField: HTMLInputElement | undefined;
  let stopped = false;
  let reading = false;
  let again = false;
  // The list as last shown, for the event handler.
  let listed: Library[] | undefined;

  const show = (fresh: Library[]) => {
    listed = fresh;
    onListed?.(fresh.map((l) => unwrap(l)));
    setStore('list', reconcile(fresh, { key: 'id' }));
  };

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
      show(fresh);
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

  /** One library as the server returned it after a change, in place of the one listed. */
  const replace = (library: Library) => {
    const list = unwrap(store.list) ?? [];
    show(list.some((l) => l.id === library.id) ? list.map((l) => (l.id === library.id ? library : l)) : [...list, library]);
  };

  onMount(() => {
    heading?.focus();
    void load();
  });
  // A library this list doesn't have (made elsewhere), or one changed, given items, or done scanning: the
  // list is read again for its name, folders, count and last scan. A running scan's progress isn't: its line
  // comes from the event itself.
  const cancelEar = onLibraryEvent((note) => {
    if (!listed) return;
    const known = listed.some((l) => l.id === note.libraryId);
    if (!known || note.kind === 'changed' || note.kind === 'items' || note.ended) void load();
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

  // ---- Dialogs ----

  const openDialog = (next: Open) => {
    setDialogErrors({});
    setWorking(false);
    setTypeChanged(false);
    setDialog(next);
  };
  const closeDialog = () => {
    setDialog(undefined);
    setWorking(false);
  };

  /** Where focus goes when a dialog closes: the button that opened it, found again by its ID. */
  const backTo = (id: string) => () => document.getElementById(id);

  /** A library's name by its ID, for the folder browser's "Already in Films". */
  const libraryName = (id: string) => store.list?.find((l) => l.id === id)?.name;

  const onEdit = (library: Library, event: SubmitEvent) => {
    event.preventDefault();
    if (working()) return;
    const form = new FormData(event.currentTarget as HTMLFormElement);
    const name = String(form.get('name') ?? '').trim();
    const type = String(form.get('type') ?? '') as ContentType;
    const nameError = checkName(name);
    if (nameError) {
      setDialogErrors({ name: nameError });
      nameField?.focus();
      return;
    }
    const change: { name?: string; content_type?: ContentType } = {};
    if (name !== library.name) change.name = name;
    if (type !== library.content_type && TYPE_CHOICES.some((c) => c.value === type)) change.content_type = type;
    if (!change.name && !change.content_type) {
      closeDialog();
      setSaid(`Nothing changed in ${library.name}.`);
      return;
    }
    // Kept now: the row is a live view of the list, and takes the new name once it's saved.
    const oldName = library.name;
    setDialogErrors({});
    setWorking(true);
    void updateLibrary(client, library.id, change)
      .then((updated) => {
        replace(updated);
        closeDialog();
        const renamed = change.name ? `Renamed ${oldName} to ${updated.name}.` : '';
        const retyped = change.content_type
          ? `${updated.name} now holds ${typeName(updated.content_type).toLowerCase()}. The server is matching every file in it again; progress shows under it.`
          : '';
        setSaid([renamed, retyped].filter(Boolean).join(' '));
      })
      .catch((error: unknown) => {
        setWorking(false);
        const found = sayEditError(error);
        setDialogErrors(found);
        if (found.name) nameField?.focus();
      });
  };

  const onAddFolder = (library: Library, event: SubmitEvent) => {
    event.preventDefault();
    if (working()) return;
    const path = String(new FormData(event.currentTarget as HTMLFormElement).get('folder') ?? '').trim();
    if (path === '') {
      setDialogErrors({ folder: "Type the folder's full path on the server, or browse to it." });
      folderField?.focus();
      return;
    }
    setDialogErrors({});
    setWorking(true);
    void addFolder(client, library.id, path)
      .then((updated) => {
        replace(updated);
        closeDialog();
        setSaid(`Added ${path} to ${updated.name}. The server is scanning it now; progress shows under it.`);
      })
      .catch((error: unknown) => {
        setWorking(false);
        const found = sayAddFolderError(error);
        setDialogErrors(found);
        if (found.folder) folderField?.focus();
      });
  };

  const onTakeOut = (library: Library, folder: LibraryFolder) => {
    if (working()) return;
    setDialogErrors({});
    setWorking(true);
    void removeFolder(client, library.id, folder.id)
      .then((updated) => {
        replace(updated);
        closeDialog();
        setSaid(`Took ${folder.path} out of ${updated.name}. Its films and episodes stay, with their watch history.`);
      })
      .catch((error: unknown) => {
        setWorking(false);
        setDialogErrors({ form: sayRemoveFolderError(error) });
      });
  };

  const onDelete = (library: Library) => {
    if (working()) return;
    setDialogErrors({});
    setWorking(true);
    void deleteLibrary(client, library.id)
      .then(() => {
        show((unwrap(store.list) ?? []).filter((l) => l.id !== library.id));
        closeDialog();
        setSaid(`Deleted ${library.name}. Its files are still on disk, and its watch history is kept.`);
      })
      .catch((error: unknown) => {
        setWorking(false);
        setDialogErrors({ form: sayDeleteError(error) });
      });
  };

  /** The dialog's own error, for what belongs to no one field. Tied to the button that would do it. */
  const formError = (id: string) => (
    <Show when={dialogErrors().form}>
      <p class="app__error" id={id} role="alert">
        {dialogErrors().form}
      </p>
    </Show>
  );
  const describedBy = (id: string) => (dialogErrors().form ? id : undefined);

  return (
    <Show when={!denied()} fallback={<NotAllowed onBack={() => props.onBack()} />}>
      <section class="app__card" aria-labelledby="libraries-heading">
        <Button onClick={() => props.onBack()}>Back to Home</Button>
        <h1 class="app__title" id="libraries-heading" tabindex="-1" ref={(el) => (heading = el)}>
          Manage libraries
        </h1>
        <p class="app__body">
          Each library's folders, and what the server found in them. Scan now looks for new and changed files, and notes files that are gone.
          Nothing here changes or deletes the files themselves.
        </p>
        <div class="app__actions">
          <Button variant="primary" onClick={() => props.onAdd()}>
            Add a library
          </Button>
        </div>
        <Status>{said()}</Status>
        <Show when={trouble()}>
          <p class="app__error" role="alert">
            {trouble()}
          </p>
          <Button onClick={() => void load()}>Try again</Button>
        </Show>
        <Show when={store.list} fallback={<Show when={!trouble()}><p class="app__status">Loading the libraries…</p></Show>}>
          {(list) => (
            <Show when={list().length > 0} fallback={<p class="app__body">No libraries yet. Add one, and its films and shows appear on Home as the server finds them.</p>}>
              <ul class="app__requests" aria-label="Your libraries">
                <For each={list()}>
                  {(library) => {
                    const lineId = domId('library-scan', library.id);
                    const errorId = domId('library-scan-error', library.id);
                    const line = () => props.scanLine(library.id, library.name);
                    const error = () => scanErrors().get(library.id);
                    const count = () => itemCountLine(library.item_count, library.content_type);
                    return (
                      <li class="app__request" aria-labelledby={domId('library-name', library.id)}>
                        <h2 class="app__heading app__request-name" id={domId('library-name', library.id)}>
                          {library.name}
                        </h2>
                        <p class="app__body">
                          {[typeName(library.content_type), foldersCount(library.folders.length), count()].filter(Boolean).join(' · ')}
                        </p>
                        <p class="app__card-note">{lastScanLine(library.last_scan, now())}</p>
                        <Show when={library.folders.length > 0}>
                          <ul class="app__list" aria-label={`Folders of ${library.name}`}>
                            <For each={library.folders}>
                              {(folder) => (
                                <li class="app__folder-row">
                                  <div>
                                    <p class="app__body app__request-name">{folder.path}</p>
                                    <p class="app__card-note">{detectedLine(folder)}</p>
                                  </div>
                                  <Button
                                    id={domId('folder-take-out', folder.id)}
                                    aria-label={`Take out ${folder.path} from ${library.name}`}
                                    onClick={() => openDialog({ kind: 'take-out', library, folder })}
                                  >
                                    Take out
                                  </Button>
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
                          <Button
                            aria-label={`Scan ${library.name} now`}
                            aria-describedby={error() ? `${lineId} ${errorId}` : lineId}
                            loading={starting().has(library.id)}
                            onClick={() => onScan(library)}
                          >
                            Scan now
                          </Button>
                          <Button
                            id={domId('library-edit', library.id)}
                            aria-label={`Rename or change type of ${library.name}`}
                            onClick={() => openDialog({ kind: 'edit', library })}
                          >
                            Rename or change type
                          </Button>
                          <Button
                            id={domId('library-add-folder', library.id)}
                            aria-label={`Add a folder to ${library.name}`}
                            onClick={() => openDialog({ kind: 'add-folder', library })}
                          >
                            Add a folder
                          </Button>
                          <Button
                            variant="danger"
                            id={domId('library-delete', library.id)}
                            aria-label={`Delete ${library.name}`}
                            onClick={() => openDialog({ kind: 'delete', library })}
                          >
                            Delete
                          </Button>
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

      <Show when={dialog()} keyed>
        {(open) => {
          const library = open.library;
          switch (open.kind) {
            case 'edit':
              return (
                <Dialog title={`Rename or change ${library.name}`} onClose={closeDialog} finalFocus={backTo(domId('library-edit', library.id))}>
                  <form class="app__form" novalidate onSubmit={(event) => onEdit(library, event)}>
                    <TextField
                      label="Name"
                      hint="What everyone sees, such as Films or Kids' shows."
                      error={dialogErrors().name}
                      id="edit-library-name"
                      name="name"
                      value={library.name}
                      autocomplete="off"
                      maxlength={200}
                      ref={(el: HTMLInputElement) => (nameField = el)}
                    />
                    <Select
                      label="What it holds"
                      hint={TYPE_CHANGE_NOTE}
                      id="edit-library-type"
                      name="type"
                      onChange={(event) => setTypeChanged(event.currentTarget.value !== library.content_type)}
                    >
                      <Show when={!TYPE_CHOICES.some((c) => c.value === library.content_type)}>
                        <option value={library.content_type} selected>
                          {typeName(library.content_type)}
                        </option>
                      </Show>
                      <For each={TYPE_CHOICES}>
                        {(choice) => (
                          <option value={choice.value} selected={choice.value === library.content_type}>
                            {choice.label}
                          </option>
                        )}
                      </For>
                    </Select>
                    {formError('edit-library-error')}
                    <Status>{working() ? 'Saving…' : ''}</Status>
                    <div class="app__actions">
                      <Button variant="primary" type="submit" loading={working()} aria-describedby={describedBy('edit-library-error')}>
                        {typeChanged() ? 'Save and scan again' : 'Save'}
                      </Button>
                      <Button onClick={closeDialog}>Cancel</Button>
                    </div>
                  </form>
                </Dialog>
              );
            case 'add-folder':
              return (
                <Dialog title={`Add a folder to ${library.name}`} onClose={closeDialog} finalFocus={backTo(domId('library-add-folder', library.id))}>
                  <form class="app__form" novalidate onSubmit={(event) => onAddFolder(library, event)}>
                    <FolderField
                      client={client}
                      id="add-folder-path"
                      name="folder"
                      hint="The full path as the server's computer sees it. Type it, or browse the server's folders. The server scans it as soon as it's added."
                      error={dialogErrors().folder}
                      libraryName={libraryName}
                      ref={(el) => (folderField = el)}
                    />
                    {formError('add-folder-error')}
                    <Status>{working() ? 'Adding the folder…' : ''}</Status>
                    <div class="app__actions">
                      <Button variant="primary" type="submit" loading={working()} aria-describedby={describedBy('add-folder-error')}>
                        Add folder
                      </Button>
                      <Button onClick={closeDialog}>Cancel</Button>
                    </div>
                  </form>
                </Dialog>
              );
            case 'take-out':
              return (
                <Dialog
                  title={`Take ${open.folder.path} out of ${library.name}?`}
                  onClose={closeDialog}
                  finalFocus={() => document.getElementById(domId('folder-take-out', open.folder.id)) ?? document.getElementById(domId('library-add-folder', library.id))}
                >
                  <p class="app__body">{TAKE_OUT_NOTE}</p>
                  {formError('take-out-error')}
                  <div class="app__actions">
                    <Button variant="danger" loading={working()} aria-describedby={describedBy('take-out-error')} onClick={() => onTakeOut(library, open.folder)}>
                      Take it out
                    </Button>
                    <Button data-autofocus onClick={closeDialog}>
                      Cancel
                    </Button>
                  </div>
                </Dialog>
              );
            case 'delete':
              return (
                <Dialog title={`Delete ${library.name}?`} onClose={closeDialog} finalFocus={() => document.getElementById(domId('library-delete', library.id)) ?? heading}>
                  <p class="app__body">{DELETE_GOES}</p>
                  <p class="app__body">{DELETE_KEPT}</p>
                  {formError('delete-library-error')}
                  <div class="app__actions">
                    <Button variant="danger" loading={working()} aria-describedby={describedBy('delete-library-error')} onClick={() => onDelete(library)}>
                      Delete library
                    </Button>
                    <Button data-autofocus onClick={closeDialog}>
                      Cancel
                    </Button>
                  </div>
                </Dialog>
              );
            default:
              return undefined;
          }
        }}
      </Show>
    </Show>
  );
}
