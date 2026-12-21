// The library grid, virtualised (WEB-033): only the rows on screen, and a few either side, are in the page,
// so a library of 10,000 titles scrolls as smoothly as one of ten. It keeps everything the plain grid
// does: one tab stop (a roving tabindex), arrows by card and by row, Home and End, and each card's place
// for a screen reader. Page Up and Page Down move a screenful. The focused card is always drawn, even when
// a wheel scrolls far from it, so focus is never dropped onto nothing. Each card is the shared PosterCard
// (WEB-019), the same one Home's rails use. Its keys are a FocusGrid's (WEB-016): at the top and bottom
// lines the arrows leave it, for the A–Z jump above or whatever is below.
import { createComputed, createEffect, createMemo, createSignal, For, on, onCleanup, onMount, type JSX } from 'solid-js';
import { cellOf, columnsFor, drawnIndices, gridHeight, rowsPerPage, scrollToShow, visibleRange } from './grid-window';
import { createFocusGrid } from '@web/focus';
import { PosterCard } from '@web/ui/poster-card';

/** What a grid can move focus to from outside, such as the A–Z jump. */
export interface GridHandle {
  focus(index: number): void;
}

/** Card sizes before the page is laid out (and in tests without layout): CSS pixels. */
const FALLBACK = { minWidth: 176, height: 110, gap: 12 } as const;

interface CardSize {
  minWidth: number;
  height: number;
  gap: number;
}

export function VirtualGrid<T>(props: {
  /** The grid's accessible name. */
  label: string;
  items: readonly T[];
  /** A stable key per item, so focus follows the same card when the order changes. */
  key: (item: T) => string;
  name: (item: T) => string;
  /** The card's name for a screen reader, with its place: "…, 3 of 10000". */
  aria: (item: T, index: number, total: number) => string;
  note?: (item: T) => string | undefined;
  /** More pages are still coming, so the total isn't known yet. */
  loading?: boolean;
  onOpen: (item: T) => void;
  handle?: (handle: GridHandle) => void;
}): JSX.Element {
  let scroller: HTMLDivElement | undefined;
  let list: HTMLUListElement | undefined;
  let probe: HTMLDivElement | undefined;
  const buttons = new Map<string, HTMLButtonElement>();
  const keyOf = new WeakMap<Element, string>();

  const [scrollTop, setScrollTop] = createSignal(0);
  const [viewport, setViewport] = createSignal(0);
  const [width, setWidth] = createSignal(0);
  const [card, setCard] = createSignal<CardSize>({ ...FALLBACK });
  // The focused card, by key, so a new sort or a fresh page keeps focus on the same title.
  const [activeKey, setActiveKey] = createSignal<string>();

  const count = () => props.items.length;
  const indexOfKey = createMemo(() => {
    const map = new Map<string, number>();
    props.items.forEach((item, i) => map.set(props.key(item), i));
    return map;
  });
  // The tab stop's index. When the focused title has gone, as after a filter, it's the first card, so the
  // grid is still reachable with Tab.
  const active = createMemo(() => {
    const key = activeKey();
    const i = key === undefined ? undefined : indexOfKey().get(key);
    return i ?? 0;
  });

  const columns = createMemo(() => columnsFor(width(), card().minWidth, card().gap));
  const rowHeight = () => card().height + card().gap;
  const range = createMemo(() => visibleRange(scrollTop(), viewport(), rowHeight(), columns(), count()));
  const drawn = createMemo(() => {
    const items = props.items;
    return drawnIndices(range(), active(), items.length).map((i) => items[i]!);
  });

  /** Reads the layout: the scroll box's size, and one card's size and gap from the stylesheet. */
  const measure = () => {
    if (!scroller) return;
    const style = list ? getComputedStyle(list) : undefined;
    const gap = parseFloat(style?.rowGap ?? '') || FALLBACK.gap;
    const minWidth = probe?.offsetWidth || FALLBACK.minWidth;
    const height = probe?.offsetHeight || FALLBACK.height;
    const next = { minWidth, height, gap };
    const now = card();
    if (now.minWidth !== next.minWidth || now.height !== next.height || now.gap !== next.gap) setCard(next);
    setWidth(list?.clientWidth || scroller.clientWidth);
    setViewport(scroller.clientHeight);
    setScrollTop(scroller.scrollTop);
  };

  onMount(() => {
    measure();
    if (typeof ResizeObserver === 'function' && scroller) {
      const observer = new ResizeObserver(() => measure());
      observer.observe(scroller);
      onCleanup(() => observer.disconnect());
    }
  });

  /** Scrolls card `index` into view if it isn't, draws it, and focuses it. */
  const focus = (index: number) => {
    const item = props.items[index];
    if (item === undefined) return;
    const key = props.key(item);
    setActiveKey(key);
    if (scroller) {
      const to = scrollToShow(index, columns(), rowHeight(), card().height, scroller.scrollTop, viewport());
      if (to !== scroller.scrollTop) {
        scroller.scrollTop = to;
        setScrollTop(scroller.scrollTop);
      }
    }
    // Drawn by now: the focused card always is.
    buttons.get(key)?.focus({ preventScroll: true });
  };
  onMount(() => props.handle?.({ focus }));

  // A new order, a fresh page that sorts in above, or a long jump of the scroll bar can move the focused
  // card's element within the list, and a browser drops focus from an element that's moved. Whether focus
  // was in the grid is read before the list is redrawn (a computed runs before the page changes), and put
  // back on the same title after. Ordinary scrolling only adds and removes cards around it.
  let hadFocus = false;
  createComputed(
    on(
      drawn,
      () => {
        const now = document.activeElement;
        hadFocus = !!list && !!now && list.contains(now);
      },
      { defer: true },
    ),
  );
  createEffect(
    on(
      drawn,
      () => {
        if (!hadFocus) return;
        hadFocus = false;
        const key = activeKey();
        const button = key === undefined ? undefined : buttons.get(key);
        if (button && document.activeElement !== button) button.focus({ preventScroll: true });
      },
      { defer: true },
    ),
  );

  createFocusGrid({
    el: () => list,
    count,
    indexOf: (node) => {
      const key = keyOf.get(node);
      return key === undefined || buttons.get(key) !== node ? undefined : indexOfKey().get(key);
    },
    focus,
    active,
    columns,
    pageRows: () => rowsPerPage(viewport(), rowHeight()),
  });

  const place = (index: number): JSX.CSSProperties => {
    const { row, column } = cellOf(index, columns());
    const cols = columns();
    const gap = card().gap;
    const cell = `((100% - ${(cols - 1) * gap}px) / ${cols})`;
    return {
      top: `${row * rowHeight()}px`,
      left: `calc(${cell} * ${column} + ${column * gap}px)`,
      width: `calc${cell}`,
      height: `${card().height}px`,
    };
  };

  return (
    <div
      class="app__vgrid-scroll"
      ref={(el) => (scroller = el)}
      onScroll={(event) => setScrollTop(event.currentTarget.scrollTop)}
    >
      <div class="app__vgrid-probe" aria-hidden="true" ref={(el) => (probe = el)} />
      <ul
        class="app__vgrid"
        ref={(el) => (list = el)}
        aria-label={props.label}
        aria-busy={props.loading ? 'true' : undefined}
        style={{ height: `${gridHeight(count(), columns(), rowHeight(), card().gap)}px` }}
      >
        <For each={drawn()}>
          {(item) => {
            const key = props.key(item);
            const index = () => indexOfKey().get(key) ?? 0;
            let button: HTMLButtonElement | undefined;
            // A fresh answer draws the same title anew; only forget the button if it's still this one.
            onCleanup(() => {
              if (buttons.get(key) === button) buttons.delete(key);
            });
            return (
              <li
                style={place(index())}
                aria-setsize={props.loading ? -1 : count()}
                aria-posinset={index() + 1}
              >
                <PosterCard
                  ref={(el: HTMLButtonElement) => {
                    button = el;
                    buttons.set(key, el);
                    keyOf.set(el, key);
                  }}
                  title={props.name(item)}
                  note={props.note?.(item)}
                  label={props.aria(item, index(), count())}
                  tabIndex={index() === active() ? 0 : -1}
                  onFocus={() => setActiveKey(key)}
                  onClick={() => props.onOpen(item)}
                />
              </li>
            );
          }}
        </For>
      </ul>
    </div>
  );
}
