// WEB-019: a rail of poster cards, moved here from the browser app's CardList (WEB-032). One row that
// scrolls sideways, as on TV; or, with `wrap`, a short grid that wraps onto more lines, such as a show's
// seasons. Either way the list is one tab stop (a roving tabindex): Tab enters it on the card last used, the
// arrows move along it, Home and End go to the ends, and in a wrapped grid Up and Down move a line, using
// the layout to count the cards across. Each card says what it is and its place, as the screen builds it.
//
// The keys come from the focus package (WEB-016): a row is a FocusRow and a wrapped grid a FocusGrid. At an
// edge the arrows leave the rail for whatever is next that way, and focus comes back to the card last used.
//
// A long library uses the browser app's virtualised grid instead, which draws only what's on screen.
import { createEffect, createMemo, createSignal, For, on, onMount, type JSX } from 'solid-js';
import { columnsOf, createFocusGrid, createFocusRow } from '@web/focus';
import { PosterCard, type PosterCardContent } from './PosterCard';
import './rail.css';

export { columnsOf, gridMove } from '@web/focus';

/** What a rail can move focus to from outside, such as the A–Z jump. */
export interface RailHandle {
  focus(index: number): void;
}

export interface RailProps<T> {
  /** The list's accessible name, usually the rail's heading. */
  label: string;
  items: readonly T[];
  /** What each card shows and says. `index` and `total` give its place ("3 of 12"). */
  card: (item: T, index: number, total: number) => PosterCardContent;
  onOpen: (item: T) => void;
  /** Wrap onto more lines instead of scrolling sideways. */
  wrap?: boolean;
  handle?: (handle: RailHandle) => void;
}

export function Rail<T>(props: RailProps<T>): JSX.Element {
  let list: HTMLUListElement | undefined;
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
    if (!props.wrap) return n;
    return columnsOf(buttons.slice(0, n).map((b) => b.offsetTop));
  };

  const group = {
    el: () => list,
    count: () => props.items.length,
    indexOf: (node: Element) => {
      const i = buttons.indexOf(node as HTMLButtonElement);
      return i >= 0 && i < props.items.length ? i : undefined;
    },
    focus,
    active,
    cards: () => buttons,
  };
  // A rail is a row or a grid for as long as it's on the page.
  // eslint-disable-next-line solid/reactivity
  if (props.wrap) createFocusGrid({ ...group, columns });
  else createFocusRow(group);

  return (
    <ul class="ui-rail" data-wrap={props.wrap ? 'true' : undefined} aria-label={props.label} ref={(el) => (list = el)}>
      <For each={props.items}>
        {(item, index) => {
          const card = createMemo(() => props.card(item, index(), props.items.length));
          return (
            <li>
              <PosterCard
                ref={(el: HTMLButtonElement) => (buttons[index()] = el)}
                title={card().title}
                note={card().note}
                label={card().label}
                art={card().art}
                watched={card().watched}
                progress={card().progress}
                tabIndex={index() === active() ? 0 : -1}
                onFocus={() => setActive(index())}
                onClick={() => props.onOpen(item)}
              />
            </li>
          );
        }}
      </For>
    </ul>
  );
}
