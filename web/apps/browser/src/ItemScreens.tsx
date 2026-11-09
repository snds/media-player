// Home, library and details screens (WEB-032, WEB-033, WEB-034) on the server's items route, so every
// profile can browse, not only admins. Plain layouts on the existing tokens; the look waits for DS-005.
// The cards, rails and the details page's header are the shared media components in @web/ui (WEB-019).
// Every list of cards is one tab stop (a roving tabindex) that arrows, Home and End move through, for a
// keyboard or a TV remote's D-pad, and every card tells a screen reader its place.
import { createMemo, createSignal, For, lazy, Show, Suspense, type JSX } from 'solid-js';
import type { ApiClient, Library, MediaFile } from '@web/api';
import { DetailsHeader } from '@web/ui/details-header';
import type { PosterCardContent } from '@web/ui/poster-card';
import { Rail } from '@web/ui/rail';
import {
  cardLabel,
  defaultVersion,
  factsLine,
  filterItems,
  hasMixedKinds,
  isPlayable,
  itemName,
  jumpIndex,
  kindOverline,
  jumpLetters,
  loadingLine,
  railsOf,
  sortItems,
  SORTS,
  versionFacts,
  type HomeRails,
  type Item,
  type ItemDetail,
  type KindFilter,
  type SortKey,
} from './items';
import type { FixMatchResult } from './fix-match';
import { fileName } from './server';
import { VirtualGrid, type GridHandle } from './VirtualGrid';

// Fix match (WEB-080) is for admins only, so it's a separate download, fetched when the dialog opens.
const FixMatch = lazy(() => import('./FixMatchDialog').then((m) => ({ default: m.FixMatchDialog })));

/** What the details page needs to offer Fix match. Given only to accounts that may manage libraries. */
export interface FixMatchAccess {
  client: ApiClient;
  /** Called once a fix is applied, with what it did and a sentence that says so. */
  onApplied: (result: FixMatchResult, said: string) => void;
}

/** A card's small line: a film's or show's year. Seasons and episodes have none. */
const yearNote = (item: Item) => (item.year != null && item.kind !== 'episode' && item.kind !== 'season' ? String(item.year) : undefined);

/** One item's card, named as GP-4 asks: title, kind, year, any extra words, and its place in the list. */
const itemCard =
  (extras?: ReadonlyMap<string, { extra?: string | undefined; progress?: number | undefined }>) =>
  (item: Item, index: number, total: number): PosterCardContent => {
    const more = extras?.get(item.id);
    return {
      title: itemName(item),
      note: more?.extra ?? yearNote(item),
      label: cardLabel(item, index, total, more?.extra),
      progress: more?.progress,
    };
  };

/**
 * Home (WEB-032, GP-4): the libraries first (library-first navigation, D6), then the rails in the core
 * order. Empty rails are left out. Search is in the account bar (WEB-035, SearchBox.tsx).
 */
export function HomeScreen(props: {
  libraries: readonly Library[];
  rails: HomeRails | undefined;
  onLibrary: (library: Library) => void;
  onItem: (item: Item) => void;
}): JSX.Element {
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
          <Rail label="Libraries" items={props.libraries} card={(l) => ({ title: l.name })} onOpen={props.onLibrary} />
        </Show>
      </section>
      <For each={rails()}>
        {(rail) => (
          <section class="app__section" aria-labelledby={`rail-${rail.id}`}>
            <h2 class="app__heading" id={`rail-${rail.id}`}>
              {rail.title}
            </h2>
            <Rail
              label={rail.title}
              items={rail.cards.map((c) => c.item)}
              card={itemCard(new Map(rail.cards.map((c) => [c.item.id, c])))}
              onOpen={props.onItem}
            />
          </section>
        )}
      </For>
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
  /** Offers Fix match (WEB-080). Left out for anyone who may not manage libraries. */
  fixMatch?: FixMatchAccess | undefined;
}): JSX.Element {
  const [fixing, setFixing] = createSignal(false);
  // A season's match follows its show's, so it has nothing to fix on its own.
  const mayFix = () => !!props.fixMatch && props.detail.kind !== 'season';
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
      <DetailsHeader
        headingId="details-heading"
        overline={kindOverline(props.detail.kind)}
        title={itemName(props.detail)}
        facts={factsLine(props.detail, playing()?.duration_ms)}
        summary={props.detail.overview}
      />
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
            <Rail label={childWord()} items={props.childItems} card={itemCard()} wrap onOpen={props.onItem} />
          </Show>
        </section>
      </Show>
      <Show when={mayFix()}>
        <section class="app__section" aria-labelledby="fix-match-heading">
          <h2 class="app__heading" id="fix-match-heading">
            Wrong match?
          </h2>
          <p class="app__body">
            If this isn't the right {props.detail.kind === 'movie' ? 'film' : props.detail.kind}, or its files belong to something else, fix it here.
          </p>
          <div class="app__actions">
            <button class="app__back" type="button" id="fix-match-open" aria-haspopup="dialog" onClick={() => setFixing(true)}>
              Fix match
            </button>
          </div>
        </section>
      </Show>
      <Show when={fixing() && props.fixMatch}>
        {(access) => (
          <Suspense fallback={<p class="app__status" role="status">Loading Fix match…</p>}>
            <FixMatch
              client={access().client}
              detail={props.detail}
              onClose={() => setFixing(false)}
              onApplied={(result, said) => {
                // Read before the dialog goes: its accessor is stale once `fixing` is false.
                const done = access().onApplied;
                setFixing(false);
                done(result, said);
              }}
              finalFocus={() => document.getElementById('fix-match-open')}
            />
          </Suspense>
        )}
      </Show>
    </section>
  );
}
