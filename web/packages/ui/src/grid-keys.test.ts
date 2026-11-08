// WEB-019: the arrow-key rules shared by the rail, the small grids and the library grid. Moved here from
// the browser app's items.test.ts with the rules themselves.
import { describe, expect, it } from 'vitest';
import { columnsOf, gridMove } from './grid-keys';

describe('keyboard and TV remote', () => {
  it('counts the columns from the cards laid out on the first row', () => {
    expect(columnsOf([0, 0, 0, 120, 120])).toBe(3);
    expect(columnsOf([0, 0, 0])).toBe(3);
    expect(columnsOf([])).toBe(1);
  });

  it('moves along a row, a row at a time up and down, and stops at the edges', () => {
    // Three across, seven cards: 0 1 2 / 3 4 5 / 6
    expect(gridMove('ArrowRight', 1, 7, 3)).toBe(2);
    expect(gridMove('ArrowRight', 2, 7, 3)).toBe(2);
    expect(gridMove('ArrowLeft', 3, 7, 3)).toBe(3);
    expect(gridMove('ArrowDown', 1, 7, 3)).toBe(4);
    expect(gridMove('ArrowDown', 4, 7, 3)).toBe(4);
    expect(gridMove('ArrowDown', 3, 7, 3)).toBe(6);
    expect(gridMove('ArrowUp', 1, 7, 3)).toBe(1);
    expect(gridMove('ArrowRight', 6, 7, 3)).toBe(6);
    expect(gridMove('Home', 5, 7, 3)).toBe(0);
    expect(gridMove('End', 0, 7, 3)).toBe(6);
    expect(gridMove('Enter', 0, 7, 3)).toBeUndefined();
    expect(gridMove('ArrowRight', 0, 0, 3)).toBeUndefined();
  });

  it('moves a screenful with Page Up and Page Down in the same column, stopping at the first and last rows', () => {
    // Four across, 30 cards (rows 0 to 7, the last holding 28 and 29), two rows to a screen.
    expect(gridMove('PageDown', 1, 30, 4, 2)).toBe(9);
    expect(gridMove('PageDown', 21, 30, 4, 2)).toBe(29);
    // From column 2 near the end, the last row has no column 2: the row above it.
    expect(gridMove('PageDown', 22, 30, 4, 2)).toBe(26);
    expect(gridMove('PageDown', 29, 30, 4, 2)).toBe(29);
    expect(gridMove('PageUp', 13, 30, 4, 2)).toBe(5);
    expect(gridMove('PageUp', 6, 30, 4, 2)).toBe(2);
    expect(gridMove('PageUp', 2, 30, 4, 2)).toBe(2);
    // A list that doesn't know its screen leaves the keys to the browser.
    expect(gridMove('PageDown', 1, 30, 4)).toBeUndefined();
    expect(gridMove('PageUp', 13, 30, 4)).toBeUndefined();
  });
});
