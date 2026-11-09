// WEB-019: where the arrow keys move focus in a rail or a grid of cards, for a keyboard or a TV remote's
// D-pad. Kept apart from the components so the rules test without a DOM. Moved here from the browser app's
// items.ts (WEB-032, WEB-033) unchanged, so the rail, the small grids and the virtualised library grid all
// move the same way; and from the ui package to the focus package (WEB-016), which owns the keys.

/**
 * How many cards fit across the grid, from each card's top edge as laid out: those on the first row
 * share its top. With no layout (all tops equal), every card counts as one row.
 */
export function columnsOf(tops: readonly number[]): number {
  if (tops.length === 0) return 1;
  const first = tops[0]!;
  const n = tops.findIndex((t) => Math.abs(t - first) > 1);
  return n < 0 ? tops.length : Math.max(1, n);
}

/**
 * Where an arrow key moves focus in a grid of `count` cards, `columns` across. Left and Right move along a
 * row and stop at its ends; Up and Down move a row, and stop at the top and bottom rather than wrapping,
 * as on TV. Home and End go to the first and last card. Any other key: undefined, so the browser keeps it.
 * A one-row rail is a grid with `count` columns.
 *
 * With `pageRows` (how many rows fit on screen), Page Up and Page Down move that many rows in the same
 * column, stopping at the first and last rows; a long library grid is too tall to walk a row at a time.
 */
export function gridMove(key: string, index: number, count: number, columns: number, pageRows?: number): number | undefined {
  if (count === 0) return undefined;
  const cols = Math.max(1, columns);
  const col = index % cols;
  const page = pageRows !== undefined ? Math.max(1, pageRows) * cols : undefined;
  switch (key) {
    case 'PageDown': {
      if (page === undefined) return undefined;
      let to = index + page;
      while (to >= count) to -= cols;
      return Math.max(index, to);
    }
    case 'PageUp':
      if (page === undefined) return undefined;
      return index - page >= 0 ? index - page : col;
    case 'ArrowLeft':
      return col === 0 ? index : index - 1;
    case 'ArrowRight':
      return col === cols - 1 || index === count - 1 ? index : index + 1;
    case 'ArrowUp':
      return index - cols >= 0 ? index - cols : index;
    case 'ArrowDown':
      return index + cols < count ? index + cols : index;
    case 'Home':
      return 0;
    case 'End':
      return count - 1;
    default:
      return undefined;
  }
}
