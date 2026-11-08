// The library grid's windowing (WEB-033): which cards to draw for where the grid is scrolled, so a library
// of 10,000 titles keeps only the rows on screen (and a few either side) in the page. Plain sums, kept
// apart from the screen so they test without a DOM.

/** Rows drawn above and below the ones on screen, so a quick scroll doesn't show empty space. */
export const OVERSCAN_ROWS = 3;

/** How many cards fit across `width`, each at least `minCard` wide with `gap` between. Never less than 1. */
export function columnsFor(width: number, minCard: number, gap: number): number {
  if (!(width > 0) || !(minCard > 0)) return 1;
  return Math.max(1, Math.floor((width + gap) / (minCard + gap)));
}

/** How many rows `count` cards make, `columns` across. */
export function rowCount(count: number, columns: number): number {
  return count <= 0 ? 0 : Math.ceil(count / Math.max(1, columns));
}

/**
 * The grid's full height, as if every card were drawn: `rowHeight` is one card's height plus the gap below
 * it, and the last row has no gap after it.
 */
export function gridHeight(count: number, columns: number, rowHeight: number, gap: number): number {
  const rows = rowCount(count, columns);
  return rows === 0 ? 0 : rows * rowHeight - gap;
}

/** The cards to draw: from `start` up to, not including, `end`. */
export interface WindowRange {
  start: number;
  end: number;
}

/**
 * The cards on screen when the grid is scrolled to `scrollTop` and `viewport` tall, plus `overscan` rows
 * either side. Whole rows only. With no height known yet (before layout), as if the viewport were
 * `fallbackRows` rows tall, so a first paint still shows cards.
 */
export function visibleRange(
  scrollTop: number,
  viewport: number,
  rowHeight: number,
  columns: number,
  count: number,
  overscan = OVERSCAN_ROWS,
  fallbackRows = 8,
): WindowRange {
  if (count <= 0) return { start: 0, end: 0 };
  const cols = Math.max(1, columns);
  const rows = rowCount(count, cols);
  if (!(rowHeight > 0)) return { start: 0, end: Math.min(count, (fallbackRows + overscan) * cols) };
  const top = Math.max(0, scrollTop);
  const height = viewport > 0 ? viewport : fallbackRows * rowHeight;
  const firstRow = Math.min(rows - 1, Math.floor(top / rowHeight));
  const lastRow = Math.min(rows - 1, Math.ceil((top + height) / rowHeight) - 1);
  const from = Math.max(0, firstRow - overscan);
  const to = Math.min(rows - 1, Math.max(firstRow, lastRow) + overscan);
  return { start: from * cols, end: Math.min(count, (to + 1) * cols) };
}

/** Where card `index` sits: its row and column. */
export function cellOf(index: number, columns: number): { row: number; column: number } {
  const cols = Math.max(1, columns);
  return { row: Math.floor(index / cols), column: index % cols };
}

/**
 * Where to scroll so card `index` is wholly on screen, moving as little as possible: up to its top when it's
 * above, down to its bottom when it's below, and not at all when it's already in view. `cardHeight` is the
 * card alone, without the gap.
 */
export function scrollToShow(index: number, columns: number, rowHeight: number, cardHeight: number, scrollTop: number, viewport: number): number {
  if (!(rowHeight > 0)) return scrollTop;
  const top = cellOf(index, columns).row * rowHeight;
  const bottom = top + cardHeight;
  if (top < scrollTop) return top;
  if (viewport > 0 && bottom > scrollTop + viewport) return Math.max(0, bottom - viewport);
  return scrollTop;
}

/** Whole rows that fit on screen: how far Page Up and Page Down move. At least one. */
export function rowsPerPage(viewport: number, rowHeight: number): number {
  if (!(rowHeight > 0) || !(viewport > 0)) return 1;
  return Math.max(1, Math.floor(viewport / rowHeight));
}

/**
 * The card indices to draw: the range, and the focused card wherever it is, so focus is never dropped when
 * the grid scrolls away from it with a wheel or a scroll bar. In order; the focused card is added once.
 */
export function drawnIndices(range: WindowRange, pinned: number | undefined, count: number): number[] {
  const out: number[] = [];
  const keep = pinned !== undefined && pinned >= 0 && pinned < count ? pinned : undefined;
  if (keep !== undefined && keep < range.start) out.push(keep);
  for (let i = range.start; i < Math.min(range.end, count); i++) out.push(i);
  if (keep !== undefined && keep >= range.end) out.push(keep);
  return out;
}
