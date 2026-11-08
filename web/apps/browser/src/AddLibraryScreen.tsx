// WEB-072: "Add a library", for accounts the server lets manage libraries. Name, the folder's full path on
// the server (typed: the server can't list its folders yet), and what it holds, or let the server work it
// out. Each error sits under its field, is tied to it for screen readers, and the first wrong field gets
// focus. Once added, the app goes to Home, where the first scan's items show as they're found. Loaded only
// when an admin opens it.
import type { ApiClient, Library } from '@web/api';
import { Button } from '@web/ui/button';
import { Status } from '@web/ui/feedback';
import { Select, TextField } from '@web/ui/field';
import { createSignal, For, Show, untrack, type JSX } from 'solid-js';
import { addLibrary, checkForm, CONTENT_CHOICES, sayAddError, type FormErrors } from './add-library';

export interface AddLibraryProps {
  client: ApiClient;
  /** Called with the new library; the app goes to Home. */
  onAdded: (library: Library) => void;
  onBack: () => void;
  /** The Back button's words, for where it goes. */
  backLabel?: string;
}

export function AddLibraryScreen(props: AddLibraryProps): JSX.Element {
  const client = untrack(() => props.client);
  const [errors, setErrors] = createSignal<FormErrors>({});
  const [working, setWorking] = createSignal(false);
  let nameField: HTMLInputElement | undefined;
  let folderField: HTMLInputElement | undefined;

  /** Shows the errors and moves focus to the first field that has one. */
  const show = (found: FormErrors) => {
    setErrors(found);
    if (found.name) nameField?.focus();
    else if (found.folder) folderField?.focus();
  };

  const onSubmit = (event: SubmitEvent) => {
    event.preventDefault();
    if (working()) return;
    const data = new FormData(event.currentTarget as HTMLFormElement);
    const form = { name: String(data.get('name') ?? ''), folder: String(data.get('folder') ?? ''), type: String(data.get('type') ?? '') };
    const found = checkForm(form);
    if (found.name || found.folder) {
      show(found);
      return;
    }
    setErrors({});
    setWorking(true);
    void addLibrary(client, form)
      .then((library) => props.onAdded(library))
      .catch((error: unknown) => show(sayAddError(error)))
      .finally(() => setWorking(false));
  };

  return (
    <section class="app__card" aria-labelledby="add-library-heading">
      <Button onClick={() => props.onBack()}>{props.backLabel ?? 'Back to Home'}</Button>
      <h1 class="app__title" id="add-library-heading">
        Add a library
      </h1>
      <p class="app__body">The server reads the folder and everything in it. Films and shows start to appear on Home within seconds.</p>
      <form class="app__form" onSubmit={onSubmit} novalidate>
        <TextField
          label="Name"
          hint="What everyone sees, such as Films or Kids' shows."
          error={errors().name}
          id="add-library-name"
          name="name"
          autocomplete="off"
          maxlength={200}
          ref={(el) => (nameField = el)}
        />

        <TextField
          label="Folder on the server"
          hint="The full path as the server's computer sees it, such as /mnt/media/films or D:\Films. Type it: this page can't browse the server's folders yet."
          error={errors().folder}
          id="add-library-folder"
          name="folder"
          autocomplete="off"
          autocapitalize="off"
          autocorrect="off"
          spellcheck={false}
          ref={(el) => (folderField = el)}
        />

        <Select
          label="What it holds"
          hint="Left to the server, it looks at the files' names and folders and picks the closest."
          id="add-library-type"
          name="type"
        >
          <For each={CONTENT_CHOICES}>{(choice) => <option value={choice.value}>{choice.label}</option>}</For>
        </Select>

        <Show when={errors().form}>
          <p class="app__error" role="alert">
            {errors().form}
          </p>
        </Show>
        {/* Said politely while the server checks the folder, which can take a moment on a large share. */}
        <Status>{working() ? 'Adding the library…' : ''}</Status>
        <Button variant="primary" type="submit" loading={working()}>
          Add library
        </Button>
      </form>
    </section>
  );
}
