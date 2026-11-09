// WEB-080: "Fix match", on an item's details page, for accounts the server lets manage libraries. Three steps,
// each one action: find the right item (the server's suggestions, or a typed title, year or ID), preview what
// the fix does to each item, then apply. The fix is one of SRV-055's three: move the ticked files to the item
// chosen, make them an item of their own (a split, which asks which side keeps the watch history), or set the
// title, year and IDs by hand. Nothing changes until Apply. Errors sit beside the control they're about; a
// refusal (409) sits beside the button that was refused. The page behind updates from `library.items_changed`.
// Fetched only when an admin opens it, with its styles.
import type { ApiClient } from '@web/api';
import { Button } from '@web/ui/button';
import { Dialog } from '@web/ui/dialog';
import { Status } from '@web/ui/feedback';
import { Checkbox, TextField } from '@web/ui/field';
import { createEffect, createMemo, createSignal, For, on, onCleanup, Show, untrack, type JSX } from 'solid-js';
import './fix-match.css';
import {
  appliedLine,
  applyFix,
  buildRequest,
  candidateNote,
  factsRows,
  fileNames,
  HISTORY_NOTE,
  idWords,
  itemHeading,
  kindWord,
  listCandidates,
  movedLine,
  previewFix,
  READ_AGAIN_NOTE,
  readIds,
  readSearch,
  readYear,
  sayCandidatesError,
  sayFixError,
  searchedLine,
  titleYear,
  type CandidateQuery,
  type FixChoice,
  type FixField,
  type FixMatchRequest,
  type FixMatchResult,
  type HistoryChoice,
  type MatchCandidateList,
} from './fix-match';
import type { ItemDetail } from './items';

export interface FixMatchProps {
  client: ApiClient;
  /** The item whose match is wrong, as its page shows it. */
  detail: ItemDetail;
  onClose: () => void;
  /** Called once a fix is applied, with what it did and a sentence that says so. */
  onApplied: (result: FixMatchResult, said: string) => void;
  /** Where focus goes when the dialog goes. */
  finalFocus?: () => HTMLElement | null | undefined;
}

type Errors = Partial<Record<FixField | 'search', string | undefined>>;

export function FixMatchDialog(props: FixMatchProps): JSX.Element {
  // Read once: the dialog is about one item, as it was when opened.
  const { client, detail } = untrack(() => ({ client: props.client, detail: props.detail }));
  const kind = kindWord(detail.kind);
  const thisName = titleYear(detail.title, detail.year);
  const holdsFiles = detail.kind === 'movie' || detail.kind === 'episode';
  const files = holdsFiles ? detail.files : [];
  const names = fileNames(files);

  const [step, setStep] = createSignal<'find' | 'preview'>('find');
  const [ticked, setTicked] = createSignal<ReadonlySet<string>>(new Set(files.length === 1 ? [files[0]!.id] : []));
  const [typed, setTyped] = createSignal<CandidateQuery>();
  const [list, setList] = createSignal<MatchCandidateList>();
  const [looking, setLooking] = createSignal(false);
  // The radio picked: `move:<item id>`, `split` or `edit`. Only edit is offered for an item with no files.
  const [picked, setPicked] = createSignal<string | undefined>(holdsFiles ? undefined : 'edit');
  const [history, setHistory] = createSignal<HistoryChoice>();
  const [title, setTitle] = createSignal('');
  const [year, setYear] = createSignal('');
  const [ids, setIds] = createSignal('');
  const [errors, setErrors] = createSignal<Errors>({});
  const [working, setWorking] = createSignal(false);
  const [preview, setPreview] = createSignal<{ request: FixMatchRequest; result: FixMatchResult }>();
  const [said, setSaid] = createSignal('');
  let stopped = false;
  let asked = 0;
  let previewHeading: HTMLHeadingElement | undefined;
  let previewButton: HTMLButtonElement | undefined;
  onCleanup(() => (stopped = true));

  const fieldRefs: Partial<Record<FixField | 'search', () => HTMLElement | null>> = {
    files: () => document.getElementById('fix-file-0'),
    choice: () => document.querySelector<HTMLElement>('input[name="fix-choice"]'),
    history: () => document.getElementById('fix-history-stays'),
    title: () => document.getElementById('fix-title'),
    year: () => document.getElementById('fix-year'),
    ids: () => document.getElementById('fix-ids'),
    search: () => document.getElementById('fix-search'),
  };
  /** Shows a problem beside its control and, for a field, takes focus there. */
  const show = (field: FixField | 'search', error: string) => {
    setErrors({ [field]: error });
    if (field !== 'form') fieldRefs[field]?.()?.focus();
  };

  /** The search the server is asked: what was typed, or else one ticked file's name, or else the item itself. */
  const query = createMemo<CandidateQuery>(() => {
    const t = typed();
    if (t) return t;
    const chosen = [...ticked()];
    return chosen.length === 1 ? { fileId: chosen[0] } : {};
  }, {}, { equals: (a, b) => JSON.stringify(a) === JSON.stringify(b) });

  createEffect(
    on(query, (q: CandidateQuery) => {
      const mine = ++asked;
      setLooking(true);
      listCandidates(client, detail.id, q)
        .then((found) => {
          if (stopped || mine !== asked) return;
          setList(found);
          setErrors((e) => ({ ...e, search: undefined, form: undefined }));
          setSaid(searchedLine(found));
          // A choice of an item no longer listed is dropped.
          const p = picked();
          if (p?.startsWith('move:') && !found.candidates.some((c) => `move:${c.item.id}` === p)) setPicked(undefined);
        })
        .catch((error: unknown) => {
          if (stopped || mine !== asked) return;
          const e = sayCandidatesError(error);
          setErrors({ [e.field]: e.error });
        })
        .finally(() => {
          if (mine === asked && !stopped) setLooking(false);
        });
    }),
  );

  const onSearch = (event: SubmitEvent) => {
    event.preventDefault();
    const text = String(new FormData(event.currentTarget as HTMLFormElement).get('search') ?? '');
    if (text.trim() === '') {
      setTyped(undefined);
      setErrors({});
      return;
    }
    const read = readSearch(text);
    if ('error' in read) return show('search', read.error);
    setErrors({});
    setTyped(read);
  };

  const toggle = (id: string, on: boolean) =>
    setTicked((all) => {
      const next = new Set(all);
      if (on) next.add(id);
      else next.delete(id);
      return next;
    });

  const choice = (): FixChoice | undefined => {
    const p = picked();
    if (!p) return undefined;
    if (p === 'split') return { kind: 'split', history: history() };
    if (p === 'edit') return { kind: 'edit' };
    return { kind: 'move', targetId: p.slice('move:'.length) };
  };

  const pickEdit = () => {
    setPicked('edit');
    // The item's own details, ready to correct. What's sent is set and locked.
    if (title() === '' && year() === '' && ids() === '') {
      setTitle(detail.title);
      setYear(detail.year != null ? String(detail.year) : '');
      setIds(detail.external_ids.map((i) => `${i.provider}:${i.value}`).join(' '));
    }
  };

  const onPreview = () => {
    if (working()) return;
    const y = readYear(year());
    const i = readIds(ids());
    const handOn = picked() === 'split' || picked() === 'edit';
    if (handOn && 'error' in y) return show('year', y.error);
    if (handOn && 'error' in i) return show('ids', i.error);
    const built = buildRequest(
      choice(),
      [...ticked()],
      handOn ? { title: title(), year: 'year' in y ? y.year : undefined, ids: 'ids' in i ? i.ids : undefined } : {},
      files.length,
    );
    if ('error' in built) return show(built.field, built.error);
    setErrors({});
    setWorking(true);
    void previewFix(client, detail.id, built.request)
      .then((result) => {
        if (stopped) return;
        setWorking(false);
        setPreview({ request: built.request, result });
        setStep('preview');
        previewHeading?.focus();
      })
      .catch((error: unknown) => {
        if (stopped) return;
        setWorking(false);
        const e = sayFixError(error, thisName);
        show(e.field, e.error);
      });
  };

  const onBackToFind = () => {
    setErrors({});
    setStep('find');
    previewButton?.focus();
  };

  const onApply = () => {
    const p = preview();
    if (!p || working()) return;
    setErrors({});
    setWorking(true);
    void applyFix(client, detail.id, p.request)
      .then((result) => {
        if (stopped) return;
        props.onApplied(result, appliedLine(result, fileNames(files, result.moved_files)));
      })
      .catch((error: unknown) => {
        if (stopped) return;
        setWorking(false);
        const e = sayFixError(error, thisName);
        // A field error found only now (the item changed since the preview) is said beside Apply too.
        setErrors({ form: e.error });
      });
  };

  const err = (field: FixField | 'search') => errors()[field];
  /** The error paragraph for a group or button, tied to it by ID. */
  const errorLine = (field: FixField | 'search', id: string) => (
    <Show when={err(field)}>
      <p class="app__error" id={id} role="alert">
        {err(field)}
      </p>
    </Show>
  );
  const describe = (field: FixField | 'search', id: string, more?: string) => [err(field) ? id : '', more ?? ''].filter(Boolean).join(' ') || undefined;
  const candidates = () => list()?.candidates ?? [];
  const allTicked = () => files.length > 0 && ticked().size >= files.length;

  return (
    <Dialog title={`Fix the match for ${thisName}`} titleId="fix-match-title" onClose={() => props.onClose()} finalFocus={() => props.finalFocus?.()}>
      <Status>{said()}</Status>
      <div hidden={step() !== 'find'} class="app__form">
        <p class="app__body">
          {holdsFiles
            ? `Find the ${kind} these files really are, preview the change, then apply it. Nothing changes until you apply.`
            : `Set this ${kind}'s title, year and IDs by hand, preview, then apply. Nothing changes until you apply.`}
        </p>

        <Show when={files.length > 0}>
          <fieldset class="app__fix-group" aria-describedby={describe('files', 'fix-files-error', 'fix-files-hint')}>
            <legend>{files.length > 1 ? 'Which files are wrong?' : 'The file'}</legend>
            <p class="app__card-note" id="fix-files-hint">
              {files.length > 1
                ? 'Tick the files that are a different ' + kind + '. With one ticked, the suggestions below are for its name.'
                : `This ${kind} has one file. It can move to another ${kind}, or you can set the details by hand.`}
            </p>
            <For each={files}>
              {(file, index) => (
                <Checkbox
                  id={`fix-file-${index()}`}
                  label={file.relative_path ?? names.get(file.id) ?? file.id}
                  checked={ticked().has(file.id)}
                  onChange={(event) => toggle(file.id, event.currentTarget.checked)}
                />
              )}
            </For>
            {errorLine('files', 'fix-files-error')}
          </fieldset>
        </Show>

        <Show when={holdsFiles}>
          <form class="app__fix-search" role="search" aria-label={`Look for the right ${kind}`} novalidate onSubmit={onSearch}>
            <TextField
              id="fix-search"
              name="search"
              label={`Look for another ${kind}`}
              hint="A title, a title and year, or an ID such as tmdb:900101 or tt9000101. Empty goes back to the suggestions."
              error={err('search')}
              autocomplete="off"
            />
            <Button type="submit" loading={looking() && !!typed()}>
              Search
            </Button>
          </form>
        </Show>

        <fieldset class="app__fix-group" aria-describedby={describe('choice', 'fix-choice-error', holdsFiles ? 'fix-searched' : undefined)}>
          <legend>{holdsFiles ? `What's the right ${kind}?` : 'What to do'}</legend>
          <Show when={holdsFiles}>
            <p class="app__card-note" id="fix-searched">
              {looking() ? 'Looking…' : list() ? searchedLine(list()!) : ''}
            </p>
            <For each={candidates()}>
              {(c) => {
                const noteId = `fix-candidate-note-${c.item.id.replace(/[^\w-]/g, '_')}`;
                return (
                  <div class="app__fix-option">
                    <label class="app__check">
                      <input
                        type="radio"
                        name="fix-choice"
                        value={`move:${c.item.id}`}
                        checked={picked() === `move:${c.item.id}`}
                        aria-describedby={noteId}
                        onChange={() => setPicked(`move:${c.item.id}`)}
                      />
                      <span>Move the ticked files to {titleYear(c.item.title, c.item.year)}</span>
                    </label>
                    <p class="app__card-note" id={noteId}>
                      {candidateNote(c)}
                    </p>
                  </div>
                );
              }}
            </For>
            <div class="app__fix-option">
              <label class="app__check">
                <input
                  type="radio"
                  name="fix-choice"
                  value="split"
                  checked={picked() === 'split'}
                  disabled={files.length < 2}
                  aria-describedby="fix-split-note"
                  onChange={() => setPicked('split')}
                />
                <span>None of these: make the ticked files a {kind} of their own</span>
              </label>
              <p class="app__card-note" id="fix-split-note">
                {files.length < 2 ? `Needs a ${kind} with two or more files, so one can stay.` : allTicked() ? 'Leave at least one file unticked: it stays here.' : `For two ${kind}s wrongly joined as one.`}
              </p>
            </div>
          </Show>
          <div class="app__fix-option">
            <label class="app__check">
              <input type="radio" name="fix-choice" value="edit" checked={picked() === 'edit'} aria-describedby="fix-edit-note" onChange={pickEdit} />
              <span>
                {holdsFiles ? `This ${kind} is right, but its title, year or IDs are wrong: set them by hand` : `Set this ${kind}'s title, year and IDs by hand`}
              </span>
            </label>
            <p class="app__card-note" id="fix-edit-note">
              What you set is locked: no scan changes it.
            </p>
          </div>
          {errorLine('choice', 'fix-choice-error')}
        </fieldset>

        <Show when={picked() === 'split'}>
          <fieldset class="app__fix-group" aria-describedby={describe('history', 'fix-history-error', 'fix-history-note')}>
            <legend>Which one keeps the watch history?</legend>
            <p class="app__card-note" id="fix-history-note">
              {HISTORY_NOTE}
            </p>
            <label class="app__check">
              <input
                id="fix-history-stays"
                type="radio"
                name="fix-history"
                value="stays"
                checked={history() === 'stays'}
                onChange={() => setHistory('stays')}
              />
              <span>{thisName}, with the files left here</span>
            </label>
            <label class="app__check">
              <input type="radio" name="fix-history" value="moves" checked={history() === 'moves'} onChange={() => setHistory('moves')} />
              <span>The new {kind}, made from the ticked files</span>
            </label>
            {errorLine('history', 'fix-history-error')}
          </fieldset>
        </Show>

        <Show when={picked() === 'split' || picked() === 'edit'}>
          <fieldset class="app__fix-group">
            <legend>{picked() === 'split' ? `The ticked files' ${kind} (optional)` : `This ${kind}'s details`}</legend>
            <TextField
              id="fix-title"
              label="Title"
              hint={picked() === 'split' ? 'Leave empty and the server reads it from the files’ own names or NFO files.' : undefined}
              error={err('title')}
              value={title()}
              maxlength={500}
              autocomplete="off"
              onInput={(event) => setTitle(event.currentTarget.value)}
            />
            <TextField
              id="fix-year"
              label="Year"
              inputmode="numeric"
              error={err('year')}
              value={year()}
              maxlength={4}
              autocomplete="off"
              onInput={(event) => setYear(event.currentTarget.value)}
            />
            <TextField
              id="fix-ids"
              label="IDs"
              hint="Such as tmdb:900101 imdb:tt9000101, one per catalogue."
              error={err('ids')}
              value={ids()}
              autocomplete="off"
              onInput={(event) => setIds(event.currentTarget.value)}
            />
          </fieldset>
        </Show>

        <Show when={step() === 'find'}>{errorLine('form', 'fix-preview-error')}</Show>
        <div class="app__actions">
          <Button
            variant="primary"
            loading={working()}
            aria-describedby={step() === 'find' ? describe('form', 'fix-preview-error') : undefined}
            ref={(el: HTMLButtonElement) => (previewButton = el)}
            onClick={onPreview}
          >
            Preview
          </Button>
          <Button onClick={() => props.onClose()}>Cancel</Button>
        </div>
      </div>

      <Show when={step() === 'preview' && preview()}>
        {(p) => {
          const shown = () => fileNames(files, p().result.moved_files);
          return (
            <div class="app__form">
              <h3 class="app__heading" id="fix-preview-heading" tabindex="-1" ref={(el) => (previewHeading = el)}>
                Check what changes. Nothing has changed yet.
              </h3>
              <For each={p().result.items}>
                {(item, index) => {
                  const headingId = `fix-item-${untrack(index)}`;
                  return (
                    <section class="app__section" aria-labelledby={headingId}>
                      <h4 class="app__body" id={headingId}>
                        {itemHeading(item, index() === 0)}
                      </h4>
                      <table class="app__fix-table" aria-labelledby={headingId}>
                        <thead>
                          <tr>
                            <td />
                            <th scope="col">Before</th>
                            <th scope="col">After</th>
                          </tr>
                        </thead>
                        <tbody>
                          <For each={factsRows(item, shown())}>
                            {(row) => (
                              <tr data-changed={row.changed ? '' : undefined}>
                                <th scope="row">
                                  {row.label}
                                  <Show when={row.changed}>
                                    <span class="app__visually-hidden"> (changes)</span>
                                  </Show>
                                </th>
                                <td>{row.before}</td>
                                <td>{row.after}</td>
                              </tr>
                            )}
                          </For>
                        </tbody>
                      </table>
                    </section>
                  );
                }}
              </For>
              <Show when={p().result.moved_files.length > 0}>
                <section class="app__section" aria-labelledby="fix-moved-heading">
                  <h4 class="app__body" id="fix-moved-heading">
                    Files that move
                  </h4>
                  <ul class="app__list">
                    <For each={p().result.moved_files}>{(m) => <li class="app__body">{movedLine(m, shown(), p().result)}</li>}</For>
                  </ul>
                </section>
              </Show>
              <Show when={p().request.action === 'edit' || p().request.title || p().request.year != null || p().request.external_ids?.length}>
                <p class="app__card-note">
                  Set by hand and locked:{' '}
                  {[
                    p().request.title ? `title “${p().request.title}”` : '',
                    p().request.year != null ? `year ${p().request.year}` : '',
                    p().request.external_ids?.length ? `IDs ${idWords(p().request.external_ids!)}` : '',
                  ]
                    .filter(Boolean)
                    .join(', ')}
                  .
                </p>
              </Show>
              <Show when={p().result.read_again}>
                <p class="app__card-note">{READ_AGAIN_NOTE}</p>
              </Show>
              {errorLine('form', 'fix-apply-error')}
              <Status>{working() ? 'Applying…' : ''}</Status>
              <div class="app__actions">
                <Button variant="primary" loading={working()} aria-describedby={describe('form', 'fix-apply-error')} onClick={onApply}>
                  Apply
                </Button>
                <Button onClick={onBackToFind}>Back</Button>
              </div>
            </div>
          );
        }}
      </Show>
    </Dialog>
  );
}
