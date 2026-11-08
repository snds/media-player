// Home, library and details screens (WEB-032, WEB-033, WEB-034) on the server's items route, so every
// profile can browse, not only admins. Plain layouts on the existing tokens; the look waits for DS-005.
// Every list of cards is one tab stop (a roving tabindex) that arrows, Home and End move through, for a
// keyboard or a TV remote's D-pad, and every card tells a screen reader its place.
import { createEffect, createMemo, createSignal, For, on, onCleanup, onMount, Show, type JSX } from 'solid-js';
import type { Library, MediaFile } from '@web/api';
import {
  cardLabel,
  cleanQuery,
  columnsOf,
  defaultVersion,
  factsLine,
  filterItems,
  gridMove,
  groupLabel,
  hasMixedKinds,
  isPlayable,
  itemName,
  jumpIndex,
  jumpLetters,
  loadingLine,
  railsOf,
  resultGroups,
  sortItems,
  SORTS,
  versionFacts,
  type HomeRails,
  type Item,
  type ItemDetail,
  type KindFilter,
  type ResultGroup,
  type SearchResults,
  type SortKey,
} from './items';
import { fileName } from './server';
import { VirtualGrid, type GridHandle } from './VirtualGrid';

/** What a list can move focus to from outside, such as the A–Z jump. */
export interface ListHandle {
  focus(index: number): void;
}

/**
 * A list of cards: a row (a rail) or a grid that wraps. One tab stop; arrows move along it, and in a grid
 * Up and Down move a row, using the layout to know how many cards fit across.
 */
export function CardList<T>(props: {
  /** The list's accessible name. */
  label: string;
  items: readonly T[];
  layout: 'row' | 'grid';
  name: (item: T) => string;
  /** A fuller name for a screen reader, such as the card's place in the row. Without it, the visible name. */
  aria?: (item: T, index: number, total: number) => string;
  note?: (item: T) => string | undefined;
  onOpen: (item: T) => void;
  handle?: (handle: ListHandle) => void;
}): JSX.Element {
  const buttons: HTMLButtonElement[] = [];
  const [active, setActive] = createSignal(0);
  // A shorter list after a filter or a fresh answer: keep the tab stop on a card that's there.
  createEffect(
    on(
      () => props.items.length,
      (n) => {
        if (active() >= n) setActive(Math.max(0, n - 1));
      },
    ),
  );

  const focus = (index: number) => {
    setActive(index);
    buttons[index]?.focus();
  };
  onMount(() => props.handle?.({ focus }));

  const columns = () => {
    const n = props.items.length;
    if (props.layout === 'row') return n;
    return columnsOf(buttons.slice(0, n).map((b) => b.offsetTop));
  };

  const onKey = (index: number, event: KeyboardEvent) => {
    const to = gridMove(event.key, index, props.items.length, columns());
    if (to === undefined) return;
    event.preventDefault();
    focus(to);
  };

  return (
    <ul class={props.layout === 'row' ? 'app__rail' : 'app__grid'} aria-label={props.label}>
      <For each={props.items}>
        {(item, index) => (
          <li>
            <button
              ref={(el) => (buttons[index()] = el)}
              class="app__card-item"
              type="button"
              tabIndex={index() === active() ? 0 : -1}
              aria-label={props.aria?.(item, index(), props.items.length)}
              onFocus={() => setActive(index())}
              onKeyDown={(event) => onKey(index(), event)}
              onClick={() => props.onOpen(item)}
            >
              <span class="app__card-title">{props.name(item)}</span>
              <Show when={props.note?.(item)}>{(note) => <span class="app__card-note">{note()}</span>}</Show>
            </button>
          </li>
        )}
      </For>
    </ul>
  );
}

/** A card's small line: a film's or show's year. Seasons and episodes have none. */
const yearNote = (item: Item) => (item.year != null && item.kind !== 'episode' && item.kind !== 'season' ? String(item.year) : undefined);

/** Cards for items, named as GP-4 asks. */
function ItemCards(props: {
  label: string;
  items: readonly Item[];
  layout: 'row' | 'grid';
  notes?: ReadonlyMap<string, string | undefined>;
  onOpen: (item: Item) => void;
  handle?: (handle: ListHandle) => void;
}): JSX.Element {
  return (
    <CardList
      label={props.label}
      items={props.items}
      layout={props.layout}
      name={itemName}
      note={(item) => props.notes?.get(item.id) ?? yearNote(item)}
      aria={(item, i, n) => cardLabel(item, i, n, props.notes?.get(item.id))}
      onOpen={props.onOpen}
      {...(props.handle ? { handle: props.handle } : {})}
    />
  );
}

/** How long typing pauses before a search goes to the server. */
export const SEARCH_PAUSE_MS = 300;

/**
 * Home (WEB-032, GP-4): the libraries first (library-first navigation, D6), a search box (GP-5), then the
 * rails in the core order. Empty rails are left out. Search results replace the rails while there's a
 * search, grouped Films, Shows, Episodes, and only ever what this profile may see: the server filters.
 */
export function HomeScreen(props: {
  libraries: readonly Library[];
  rails: HomeRails | undefined;
  search: (q: string) => Promise<SearchResults>;
  onLibrary: (library: Library) => void;
  onItem: (item: Item) => void;
}): JSX.Element {
  const [query, setQuery] = createSignal('');
  const [groups, setGroups] = createSignal<ResultGroup[]>();
  const [said, setSaid] = createSignal('');
  let asked = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(timer));

  const run = async (raw: string) => {
    clearTimeout(timer);
    const q = cleanQuery(raw);
    const mine = ++asked;
    if (!q) {
      setGroups(undefined);
      setSaid('');
      return;
    }
    setSaid('Searching…');
    try {
      const found = resultGroups(await props.search(q));
      if (mine !== asked) return;
      setGroups(found);
      setSaid(found.length ? found.map(groupLabel).join('. ') : `Nothing called "${q}" in your library.`);
    } catch (error) {
      if (mine !== asked) return;
      setGroups([]);
      setSaid(error instanceof Error ? error.message : String(error));
    }
  };

  const onInput = (value: string) => {
    setQuery(value);
    clearTimeout(timer);
    timer = setTimeout(() => void run(value), SEARCH_PAUSE_MS);
  };

  const rails = createMemo(() => (props.rails ? railsOf(props.rails) : []));

  return (
    <section class="app__card" aria-labelledby="home-heading">
      <h1 class="app__title" id="home-heading">
        Home
      </h1>
      <section class="app__section" aria-labelledby="libraries-heading">
        <h2 class="app__heading" id="libraries-heading">
          Libraries
        </h2>
        <Show when={props.libraries.length > 0} fallback={<p class="app__body">There are no libraries here yet.</p>}>
          <CardList
            label="Libraries"
            items={props.libraries}
            layout="row"
            name={(l) => l.name}
            onOpen={props.onLibrary}
          />
        </Show>
      </section>
      <form
        class="app__search"
        role="search"
        aria-label="Search your libraries"
        onSubmit={(event) => {
          event.preventDefault();
          void run(query());
        }}
      >
        <label class="app__field">
          <span>Search</span>
          <input
            name="q"
            type="search"
            autocomplete="off"
            maxLength={200}
            value={query()}
            onInput={(event) => onInput(event.currentTarget.value)}
          />
        </label>
      </form>
      <p class="app__body" aria-live="polite">
        {said()}
      </p>
      <Show
        when={groups()}
        fallback={
          <For each={rails()}>
            {(rail) => (
              <section class="app__section" aria-labelledby={`rail-${rail.id}`}>
                <h2 class="app__heading" id={`rail-${rail.id}`}>
                  {rail.title}
                </h2>
                <ItemCards
                  label={rail.title}
                  items={rail.cards.map((c) => c.item)}
                  notes={new Map(rail.cards.map((c) => [c.item.id, c.extra]))}
                  layout="row"
                  onOpen={props.onItem}
                />
              </section>
            )}
          </For>
        }
      >
        {(found) => (
          <For each={found()}>
            {(group) => (
              <section class="app__section" aria-label={groupLabel(group)}>
                <h2 class="app__heading">{group.title}</h2>
                <ItemCards label={group.title} items={group.items} layout="grid" onOpen={props.onItem} />
              </section>
            )}
          </For>
        )}
      </Show>
    </section>
  );
}

/**
 * A library (WEB-033, GP-5): its films and shows as a grid, with Sort, a Films/Shows filter when it holds
 * both, and an A–Z jump when sorted by title. The jump moves focus to the first card under that letter,
 * scrolling to it however far down it is. The grid is virtualised (VirtualGrid), so 10,000 titles scroll
 * smoothly. `loading` means more pages are still arriving: the grid shows what has come so far.
 */
export function LibraryScreen(props: {
  library: Library;
  items: readonly Item[];
  loading?: boolean;
  onBack: () => void;
  onItem: (item: Item) => void;
}): JSX.Element {
  const [sort, setSort] = createSignal<SortKey>('title');
  const [kind, setKind] = createSignal<KindFilter>('all');
  const shown = createMemo(() => sortItems(filterItems(props.items, kind()), sort()));
  let grid: GridHandle | undefined;

  const jump = (letter: string) => {
    const i = jumpIndex(shown(), letter);
    if (i !== undefined) grid?.focus(i);
  };

  return (
    <section class="app__card" aria-labelledby="library-heading">
      <button class="app__back" type="button" onClick={() => props.onBack()}>
        Back to Home
      </button>
      <h1 class="app__title" id="library-heading">
        {props.library.name}
      </h1>
      <Show when={props.items.length > 0} fallback={<p class="app__body">Nothing here yet.</p>}>
        <div class="app__tools">
          <label class="app__field">
            <span>Sort by</span>
            <select value={sort()} onChange={(event) => setSort(event.currentTarget.value as SortKey)}>
              <For each={SORTS}>{(s) => <option value={s.key}>{s.label}</option>}</For>
            </select>
          </label>
          <Show when={hasMixedKinds(props.items)}>
            <label class="app__field">
              <span>Show</span>
              <select value={kind()} onChange={(event) => setKind(event.currentTarget.value as KindFilter)}>
                <option value="all">Films and shows</option>
                <option value="movie">Films</option>
                <option value="show">Shows</option>
              </select>
            </label>
          </Show>
        </div>
        <Show when={sort() === 'title' && shown().length > 1}>
          <nav class="app__jump" aria-label="Jump to letter">
            <For each={jumpLetters(shown())}>
              {(letter) => (
                <button class="app__letter" type="button" aria-label={letter === '#' ? 'Jump to numbers and symbols' : `Jump to ${letter}`} onClick={() => jump(letter)}>
                  {letter}
                </button>
              )}
            </For>
          </nav>
        </Show>
        <Show when={props.loading}>
          <p class="app__body">{loadingLine(props.items.length)}</p>
        </Show>
        <VirtualGrid
          label={props.library.name}
          items={shown()}
          key={(item) => item.id}
          name={itemName}
          note={yearNote}
          aria={(item, i, n) => cardLabel(item, i, n, undefined, props.loading ?? false)}
          loading={props.loading ?? false}
          onOpen={props.onItem}
          handle={(h) => (grid = h)}
        />
      </Show>
    </section>
  );
}

/**
 * Details (WEB-034, GP-6). A film or episode: the facts line, the summary, and every version with its
 * picture, sound and subtitle languages before Play, so they can be checked first. With more than one,
 * the viewer picks which plays. A show lists its seasons; a season its episodes.
 */
export function DetailsScreen(props: {
  detail: ItemDetail;
  childItems: readonly Item[];
  backLabel: string;
  onBack: () => void;
  onItem: (item: Item) => void;
  onPlay: (file: MediaFile) => void;
}): JSX.Element {
  // The viewer's pick, if any; otherwise the default. A fresh answer without the picked version falls back.
  const [picked, setPicked] = createSignal<string>();
  const playing = () => props.detail.files.find((f) => f.id === picked() && isPlayable(f)) ?? defaultVersion(props.detail.files);
  const holdsFiles = () => props.detail.kind === 'movie' || props.detail.kind === 'episode';
  const childWord = () => (props.detail.kind === 'show' ? 'Seasons' : 'Episodes');

  return (
    <section class="app__card" aria-labelledby="details-heading">
      <button class="app__back" type="button" onClick={() => props.onBack()}>
        {props.backLabel}
      </button>
      <h1 class="app__title" id="details-heading">
        {itemName(props.detail)}
      </h1>
      <Show when={factsLine(props.detail, playing()?.duration_ms)}>{(line) => <p class="app__body">{line()}</p>}</Show>
      <Show when={props.detail.overview}>{(text) => <p class="app__body">{text()}</p>}</Show>
      <Show when={holdsFiles()}>
        <Show
          when={props.detail.files.length > 0}
          fallback={<p class="app__body">This isn't available right now.</p>}
        >
          <fieldset class="app__versions">
            <legend class="app__heading">{props.detail.files.length > 1 ? 'Versions' : 'Version'}</legend>
            <For each={props.detail.files}>
              {(file, index) => {
                const facts = () => versionFacts(file, index());
                return (
                  <div class="app__version">
                    <label class="app__check">
                      <input
                        type="radio"
                        name="version"
                        value={file.id}
                        checked={playing()?.id === file.id}
                        disabled={!isPlayable(file)}
                        onChange={() => setPicked(file.id)}
                      />
                      <span>
                        {facts().name}
                        {/* Admins get the file's name, which tells copies apart; nobody else gets a path. */}
                        {file.relative_path ? ` (${fileName(file)})` : ''}
                        {isPlayable(file) ? '' : ': not available right now'}
                      </span>
                    </label>
                    <dl class="app__facts">
                      <dt>Length</dt>
                      <dd>{facts().length ?? 'Not known'}</dd>
                      <dt>Picture</dt>
                      <dd>{facts().picture}</dd>
                      <dt>Sound</dt>
                      <dd>{facts().sound.join('; ')}</dd>
                      <dt>Subtitles</dt>
                      <dd>{facts().subtitles.length ? facts().subtitles.join('; ') : 'None'}</dd>
                    </dl>
                  </div>
                );
              }}
            </For>
          </fieldset>
          <Show when={playing()} fallback={<p class="app__body">This isn't available right now.</p>}>
            {(file) => (
              <button class="app__button" type="button" onClick={() => props.onPlay(file())}>
                Play
              </button>
            )}
          </Show>
        </Show>
      </Show>
      <Show when={!holdsFiles()}>
        <section class="app__section" aria-labelledby="children-heading">
          <h2 class="app__heading" id="children-heading">
            {childWord()}
          </h2>
          <Show when={props.childItems.length > 0} fallback={<p class="app__body">Nothing here yet.</p>}>
            <ItemCards label={childWord()} items={props.childItems} layout="grid" onOpen={props.onItem} />
          </Show>
        </section>
      </Show>
    </section>
  );
}
