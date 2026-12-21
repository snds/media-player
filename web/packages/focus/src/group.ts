// WEB-016: FocusRow and FocusGrid, the Solid side of a rail or a grid of cards. The rail draws its own
// cards and keeps its own tab stop (a roving tabindex); this wires its list into the page's focus engine:
// the arrows inside it by its own rules, out of it at its edges (Norigin, then reading order), the press of
// a pointer, and the "never lost" guard's way back to the same place in it.
import { onCleanup, onMount } from 'solid-js';
import { ARROWS, useFocusEngine, type Direction } from './engine';
import { gridMove } from './grid-keys';

export interface FocusGroupOptions {
  /** The list around the cards. */
  el: () => HTMLElement | undefined;
  /** How many cards there are now. */
  count: () => number;
  /** Which card `node` is, if it's one of these. */
  indexOf: (node: Element) => number | undefined;
  /** Focuses card `index`, scrolling to it or drawing it first if need be. */
  focus: (index: number) => void;
  /** The card with the tab stop: the one focus comes back to. */
  active: () => number;
  /** The cards' elements now, for keeping the column when focus first comes in from above or below. */
  cards?: () => readonly (HTMLElement | undefined)[];
}

/** The card nearest `x` across, by the middle of each. */
function nearestAcross(cards: readonly (HTMLElement | undefined)[], x: number): number | undefined {
  let best: number | undefined;
  let gap = Infinity;
  cards.forEach((card, i) => {
    if (!card?.isConnected) return;
    const r = card.getBoundingClientRect();
    if (r.width === 0 && r.height === 0) return;
    const d = Math.abs(r.left + r.width / 2 - x);
    if (d < gap) {
      gap = d;
      best = i;
    }
  });
  return best;
}

/**
 * Wires a rail or grid into the focus engine, with `move` for where a key goes inside it: a card's index,
 * the same index at an edge, or undefined for a key it doesn't use. Call it in the component; it starts on mount and stops on
 * cleanup.
 *
 * Inside, `move` decides. At an edge (a move that stays put), the arrows leave: Up and Down to whatever is
 * next that way, Left and Right to a rail or grid beside it, if any. Coming back, focus lands on the card
 * last used (rule 2). The first time focus comes in from above or below, it lands on the card nearest the
 * column it came from (rule 3).
 */
function createFocusGroup(options: FocusGroupOptions, move: (key: string, index: number) => number | undefined): void {
  const { engine, release } = useFocusEngine();
  onCleanup(release);
  let visited = false;

  const entry = {
    el: undefined as unknown as HTMLElement,
    indexOf: (node: Element) => options.indexOf(node),
    enter(from: DOMRect | undefined, direction: Direction | undefined) {
      const n = options.count();
      if (n === 0) return;
      let to = Math.min(options.active(), n - 1);
      if (!visited && from && (direction === 'up' || direction === 'down') && options.cards) {
        to = nearestAcross(options.cards().slice(0, n), from.left + from.width / 2) ?? to;
      }
      options.focus(to);
    },
    recover(index: number) {
      const n = options.count();
      if (n === 0) return false;
      options.focus(Math.max(0, Math.min(index, n - 1)));
      return true;
    },
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey) return;
    const target = event.target as Element;
    const index = options.indexOf(target);
    if (index === undefined) return;
    const to = event.shiftKey ? undefined : move(event.key, index);
    if (to === undefined) return;
    event.preventDefault();
    if (to !== index) return options.focus(to);
    const direction = ARROWS[event.key];
    if (direction && target instanceof HTMLElement) void engine.leave(entry, target, direction);
  };
  const onFocusIn = (event: FocusEvent) => {
    if (event.target instanceof Element && options.indexOf(event.target) !== undefined) visited = true;
  };

  onMount(() => {
    const el = options.el();
    if (!el) return;
    entry.el = el;
    const remove = engine.addGroup(entry);
    el.addEventListener('keydown', onKeyDown);
    el.addEventListener('focusin', onFocusIn);
    onCleanup(() => {
      remove();
      el.removeEventListener('keydown', onKeyDown);
      el.removeEventListener('focusin', onFocusIn);
    });
  });
}

/**
 * FocusRow: one row of cards that scrolls sideways. Left and Right move along it and stop at its ends,
 * Home and End go to them, and Up and Down leave it.
 */
export function createFocusRow(options: FocusGroupOptions): void {
  createFocusGroup(options, (key, index) => gridMove(key, index, options.count(), options.count()));
}

export interface FocusGridOptions extends FocusGroupOptions {
  /** How many cards fit across now. */
  columns: () => number;
  /** How many lines fit on screen, for Page Up and Page Down. Without it, those keys are left alone. */
  pageRows?: () => number | undefined;
}

/**
 * FocusGrid: cards on several lines. The arrows move by card and by line, Home and End go to the first and
 * last card, Page Up and Page Down by a screenful; Up on the top line and Down on the bottom one leave it.
 */
export function createFocusGrid(options: FocusGridOptions): void {
  createFocusGroup(options, (key, index) => gridMove(key, index, options.count(), options.columns(), options.pageRows?.()));
}
