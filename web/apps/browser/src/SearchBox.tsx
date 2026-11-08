// The search field in the account bar (WEB-035, GP-5, J14), loaded as its own chunk after sign-in. It
// follows the ARIA combobox pattern: focus stays in the field, Up and Down move a highlight through the
// results (aria-activedescendant), Enter opens the highlighted one, and Escape clears. The results are one
// list box with a group per kind, each named with its count, and a polite line says what landed. "/"
// anywhere outside a text field moves to the field. The rules are in search.ts.
import { createMemo, createSignal, For, onCleanup, onMount, Show, untrack, type JSX } from 'solid-js';
import type { ApiClient } from '@web/api';
import { itemName, type Item } from './items';
import {
  countWords,
  EMPTY_HINT,
  EMPTY_VIEW,
  FIRST_PAGE,
  groupLabel,
  isSearchShortcut,
  MORE_PAGE,
  moveHighlight,
  needsShowAll,
  optionLabel,
  PREVIEW,
  SearchRunner,
  showAllLabel,
  summary,
  type ResultGroup,
  type SearchView,
} from './search';
import { searchItems, searchMore } from './server';

/** One row in the list box: a result, a group's "Show all", or the way back from it. */
type Option =
  | { id: string; type: 'item'; item: Item }
  | { id: string; type: 'all'; group: ResultGroup }
  | { id: string; type: 'back' };

/** A section of the list box: a group's title and count, and its rows. */
interface Section {
  group: ResultGroup;
  options: Option[];
}

const LISTBOX_ID = 'search-results';
const optionId = (group: ResultGroup, item: Item) => `search-${group.key}-${item.id}`;

export function SearchBox(props: {
  client: ApiClient;
  onOpen: (item: Item) => void;
  /** Whether the browser thinks it's online. navigator.onLine in the app. */
  online?: () => boolean;
  setTimer?: (fn: () => void, ms: number) => () => void;
}): JSX.Element {
  const [text, setText] = createSignal('');
  const [view, setView] = createSignal<SearchView>(EMPTY_VIEW);
  const [open, setOpen] = createSignal(false);
  const [active, setActive] = createSignal(-1);
  let field: HTMLInputElement | undefined;
  let box: HTMLDivElement | undefined;

  // Read once: the runner keeps the timer it starts with.
  const setTimer = untrack(() => props.setTimer);
  const runner = new SearchRunner({
    search: (q, signal) => searchItems(props.client, q, signal, FIRST_PAGE),
    more: (q, kind, cursor, signal) => searchMore(props.client, q, kind, cursor, signal, MORE_PAGE),
    onView: (next) => {
      const before = view();
      setView(next);
      // A new answer, or another group opened: the highlight starts again. Later pages keep it.
      if (next.query !== before.query || next.expanded !== before.expanded) setActive(-1);
    },
    online: () => props.online?.() ?? true,
    ...(setTimer ? { setTimer } : {}),
  });
  onCleanup(() => runner.stop());

  // "/" from anywhere but a text field: to the search field, without typing the slash.
  onMount(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!isSearchShortcut(event)) return;
      event.preventDefault();
      field?.focus();
    };
    document.addEventListener('keydown', onKey);
    onCleanup(() => document.removeEventListener('keydown', onKey));
  });

  /** The sections on show: every group with its first few, or one group in full after "Show all". */
  const sections = createMemo<Section[]>(() => {
    const v = view();
    const groups = v.groups ?? [];
    const full = groups.find((g) => g.key === v.expanded);
    if (full) {
      return [{ group: full, options: [{ id: 'search-back', type: 'back' }, ...full.items.map((item): Option => ({ id: optionId(full, item), type: 'item', item }))] }];
    }
    return groups.map((group) => ({
      group,
      options: [
        ...group.items.slice(0, PREVIEW).map((item): Option => ({ id: optionId(group, item), type: 'item', item })),
        ...(needsShowAll(group) ? [{ id: `search-all-${group.key}`, type: 'all' as const, group }] : []),
      ],
    }));
  });
  const options = createMemo(() => sections().flatMap((s) => s.options));
  const activeId = () => options()[active()]?.id;
  const indexOf = createMemo(() => new Map(options().map((o, i) => [o.id, i])));

  /** The polite line: the hint, the problem, "Searching…" before the first results, or what landed. */
  const said = createMemo(() => {
    const v = view();
    if (v.problem) return v.problem;
    if (v.query !== undefined && v.groups) {
      const full = v.groups.find((g) => g.key === v.expanded);
      if (full) return `${groupLabel(full)}${v.loadingMore ? ', more arriving' : ''}.`;
      return summary(v.query, v.groups);
    }
    if (v.pending) return 'Searching…';
    return text().trim() ? '' : EMPTY_HINT;
  });

  const showing = () => open() && (view().groups !== undefined || said() !== '');

  const choose = (option: Option) => {
    if (option.type === 'all') {
      runner.expand(option.group.key);
      field?.focus();
      return;
    }
    if (option.type === 'back') {
      runner.collapse();
      field?.focus();
      return;
    }
    setOpen(false);
    props.onOpen(option.item);
  };

  const highlight = (index: number) => {
    setActive(index);
    const id = options()[index]?.id;
    if (id) document.getElementById(id)?.scrollIntoView?.({ block: 'nearest' });
  };

  const onKeyDown = (event: KeyboardEvent) => {
    const to = moveHighlight(event.key, active(), options().length);
    if (to !== undefined) {
      event.preventDefault();
      setOpen(true);
      highlight(to);
      return;
    }
    if (event.key === 'Enter') {
      event.preventDefault();
      const option = options()[active()];
      if (option) choose(option);
      else {
        setOpen(true);
        runner.submit(text());
      }
      return;
    }
    if (event.key === 'Escape') {
      // Escape clears; with nothing to clear, it closes the list.
      if (text() || view().groups || view().problem) {
        event.preventDefault();
        setText('');
        runner.clear();
      } else {
        setOpen(false);
      }
    }
  };

  const onInput = (value: string) => {
    setText(value);
    setOpen(true);
    runner.input(value);
  };

  // Leaving the search for anywhere else on the page closes the list; the text and results stay for later.
  const onFocusOut = (event: FocusEvent) => {
    const to = event.relatedTarget as Node | null;
    if (!to || !box?.contains(to)) setOpen(false);
  };

  return (
    <div class="app__search" ref={(el) => (box = el)} onFocusOut={onFocusOut}>
      <form
        role="search"
        aria-label="Search your libraries"
        onSubmit={(event) => {
          event.preventDefault();
          runner.submit(text());
        }}
      >
        <label class="app__search-field">
          <span>Search</span>
          <input
            ref={(el) => (field = el)}
            name="q"
            type="search"
            role="combobox"
            autocomplete="off"
            spellcheck={false}
            maxLength={200}
            aria-autocomplete="list"
            aria-controls={LISTBOX_ID}
            aria-expanded={showing() && options().length > 0}
            aria-activedescendant={activeId()}
            aria-keyshortcuts="/"
            aria-describedby="search-said"
            value={text()}
            onInput={(event) => onInput(event.currentTarget.value)}
            onFocus={() => setOpen(true)}
            onKeyDown={onKeyDown}
          />
        </label>
      </form>
      {/* Always in the page and never drawn, so the line is heard when it changes. */}
      <p id="search-said" class="app__visually-hidden" aria-live="polite">
        {open() ? said() : ''}
      </p>
      {/* Over the screen, not in the bar's flow, so opening and closing it never moves what's under the pointer. */}
      <div class="app__search-panel" hidden={!showing()}>
        <Show when={said()}>
          <p class="app__search-said" aria-hidden="true">
            {said()}
          </p>
        </Show>
        <div id={LISTBOX_ID} role="listbox" aria-label="Search results" aria-busy={view().pending !== undefined || view().loadingMore}>
          <For each={sections()}>
            {(section) => (
              <div role="group" aria-label={groupLabel(section.group)}>
                <p class="app__search-group" aria-hidden="true">
                  <span class="app__heading">{section.group.title}</span>{' '}
                  <span class="app__card-note">{countWords(section.group)}</span>
                </p>
                <For each={section.options}>
                  {(option) => {
                    const index = () => indexOf().get(option.id) ?? -1;
                    return (
                      <div
                        id={option.id}
                        role="option"
                        class="app__search-option"
                        aria-selected={active() === index()}
                        aria-label={option.type === 'item' ? optionLabel(option.item) : undefined}
                        // Keeps focus in the field, so the list doesn't close before the click lands.
                        onMouseDown={(event) => event.preventDefault()}
                        onClick={() => choose(option)}
                      >
                        <Show when={option.type === 'item' && option.item} fallback={option.type === 'all' ? showAllLabel(section.group) : 'Back to all results'}>
                          {(item) => (
                            <>
                              <span class="app__card-title">{itemName(item())}</span>
                              <Show when={item().year != null && item().kind !== 'episode'}>
                                <span class="app__card-note">{item().year}</span>
                              </Show>
                            </>
                          )}
                        </Show>
                      </div>
                    );
                  }}
                </For>
              </div>
            )}
          </For>
        </div>
      </div>
    </div>
  );
}
