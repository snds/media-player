import { describe, expect, it } from 'vitest';
import { cellOf, columnsFor, drawnIndices, gridHeight, rowCount, rowsPerPage, scrollToShow, visibleRange } from './grid-window';

describe('the library grid window (WEB-033)', () => {
  it('fits as many cards across as their least width allows, and never fewer than one', () => {
    // 176 wide with 12 between: 4 fit in 800 (4 × 176 + 3 × 12 = 740), 5 need 928.
    expect(columnsFor(800, 176, 12)).toBe(4);
    expect(columnsFor(928, 176, 12)).toBe(5);
    expect(columnsFor(927, 176, 12)).toBe(4);
    expect(columnsFor(100, 176, 12)).toBe(1);
    expect(columnsFor(0, 176, 12)).toBe(1);
    expect(columnsFor(800, 0, 12)).toBe(1);
  });

  it('counts rows and the full height without a gap after the last row', () => {
    expect(rowCount(10_000, 5)).toBe(2000);
    expect(rowCount(10_001, 5)).toBe(2001);
    expect(rowCount(0, 5)).toBe(0);
    expect(gridHeight(10, 4, 122, 12)).toBe(3 * 122 - 12);
    expect(gridHeight(0, 4, 122, 12)).toBe(0);
  });

  it('draws the rows on screen and three either side, whole rows only', () => {
    // Rows 122 tall, a 600-tall screen at the top: rows 0 to 4 show, 5 to 7 are the overscan.
    expect(visibleRange(0, 600, 122, 4, 10_000)).toEqual({ start: 0, end: 32 });
    // Scrolled to row 100 exactly: rows 100 to 104 show, 97 to 107 are drawn.
    expect(visibleRange(100 * 122, 600, 122, 4, 10_000)).toEqual({ start: 97 * 4, end: 108 * 4 });
    // Half a row in: row 100 is partly hidden at the top, row 105 partly shown at the bottom.
    expect(visibleRange(100 * 122 + 61, 600, 122, 4, 10_000)).toEqual({ start: 97 * 4, end: 109 * 4 });
  });

  it('stops at the ends, and the last row may be short', () => {
    // 10 cards, 4 across: rows 0, 1 and 2 (cards 8 and 9).
    expect(visibleRange(0, 600, 122, 4, 10)).toEqual({ start: 0, end: 10 });
    // Scrolled past the end, as a bounce can: still the last rows.
    expect(visibleRange(99_999, 600, 122, 4, 10)).toEqual({ start: 0, end: 10 });
    expect(visibleRange(-50, 600, 122, 4, 10_000)).toEqual({ start: 0, end: 32 });
    expect(visibleRange(0, 600, 122, 4, 0)).toEqual({ start: 0, end: 0 });
  });

  it('draws a fixed few rows before the layout is known', () => {
    expect(visibleRange(0, 0, 122, 4, 10_000)).toEqual({ start: 0, end: (8 + 3) * 4 });
    expect(visibleRange(0, 600, 0, 4, 10_000)).toEqual({ start: 0, end: (8 + 3) * 4 });
    expect(visibleRange(0, 0, 0, 1, 3)).toEqual({ start: 0, end: 3 });
  });

  it('keeps the drawn cards to a screenful plus the overscan, however far down', () => {
    const cols = 5;
    for (const top of [0, 50_000, 123_456, 243_878]) {
      const { start, end } = visibleRange(top, 900, 122, cols, 10_000);
      expect(end - start).toBeLessThanOrEqual((Math.ceil(900 / 122) + 1 + 2 * 3) * cols);
      expect(end).toBeGreaterThan(start);
    }
  });

  it("finds a card's row and column", () => {
    expect(cellOf(0, 4)).toEqual({ row: 0, column: 0 });
    expect(cellOf(9, 4)).toEqual({ row: 2, column: 1 });
    expect(cellOf(9, 0)).toEqual({ row: 9, column: 0 });
  });

  it('scrolls as little as it can to show a card, and not at all when it shows already', () => {
    // A 600-tall screen at 1220 (row 10 at the top); cards 110 tall in rows 122 apart; 4 across.
    expect(scrollToShow(40, 4, 122, 110, 1220, 600)).toBe(1220);
    // Row 9, just above: up to its top.
    expect(scrollToShow(36, 4, 122, 110, 1220, 600)).toBe(9 * 122);
    // Row 14 ends at 14 × 122 + 110 = 1818, and the screen at 1220 + 600 = 1820, so it shows.
    expect(scrollToShow(56, 4, 122, 110, 1220, 600)).toBe(1220);
    // Row 15 ends at 1940: down so its bottom meets the screen's.
    expect(scrollToShow(60, 4, 122, 110, 1220, 600)).toBe(1940 - 600);
    // The last of 10,000, far below.
    expect(scrollToShow(9999, 4, 122, 110, 0, 600)).toBe(2499 * 122 + 110 - 600);
    // No layout yet: stays put.
    expect(scrollToShow(9999, 4, 0, 110, 0, 600)).toBe(0);
  });

  it('pages by whole rows that fit, at least one', () => {
    expect(rowsPerPage(600, 122)).toBe(4);
    expect(rowsPerPage(100, 122)).toBe(1);
    expect(rowsPerPage(0, 122)).toBe(1);
  });

  it('always draws the focused card, once, in order, even far from the window', () => {
    expect(drawnIndices({ start: 4, end: 8 }, 6, 100)).toEqual([4, 5, 6, 7]);
    expect(drawnIndices({ start: 4, end: 8 }, 1, 100)).toEqual([1, 4, 5, 6, 7]);
    expect(drawnIndices({ start: 4, end: 8 }, 90, 100)).toEqual([4, 5, 6, 7, 90]);
    expect(drawnIndices({ start: 4, end: 8 }, undefined, 100)).toEqual([4, 5, 6, 7]);
    // A focused card that isn't in the list any more isn't drawn.
    expect(drawnIndices({ start: 0, end: 3 }, 7, 3)).toEqual([0, 1, 2]);
  });
});
