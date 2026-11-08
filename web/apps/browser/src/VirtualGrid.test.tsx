// The virtualised library grid (WEB-033) in jsdom, with a stand-in layout: an 800 × 600 scroll box and
// cards 176 wide (least) and 110 tall with 12 between, so 4 fit across and rows are 122 apart. jsdom
// lays nothing out, so those sizes are given here; the real layout is measured in headless Chromium
// (web/e2e/src/library-scroll.e2e.test.ts).
import { cleanup, fireEvent, render, screen, within } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { VirtualGrid, type GridHandle } from './VirtualGrid';

interface Film {
  id: string;
  title: string;
}

const films = (n: number): Film[] => Array.from({ length: n }, (_, i) => ({ id: `f${i}`, title: `Film ${i + 1}` }));

const ROW = 122;
const scrollTops = new WeakMap<Element, number>();
const saved: [string, PropertyDescriptor | undefined][] = [];

function stub(name: string, descriptor: PropertyDescriptor) {
  saved.push([name, Object.getOwnPropertyDescriptor(HTMLElement.prototype, name)]);
  Object.defineProperty(HTMLElement.prototype, name, { configurable: true, ...descriptor });
}

beforeAll(() => {
  const is = (el: HTMLElement, cls: string) => el.classList.contains(cls);
  stub('clientWidth', { get(this: HTMLElement) { return is(this, 'app__vgrid-scroll') || is(this, 'app__vgrid') ? 800 : 0; } });
  stub('clientHeight', { get(this: HTMLElement) { return is(this, 'app__vgrid-scroll') ? 600 : 0; } });
  stub('offsetWidth', { get(this: HTMLElement) { return is(this, 'app__vgrid-probe') ? 176 : 0; } });
  stub('offsetHeight', { get(this: HTMLElement) { return is(this, 'app__vgrid-probe') ? 110 : 0; } });
  stub('scrollTop', {
    get(this: HTMLElement) {
      return scrollTops.get(this) ?? 0;
    },
    set(this: HTMLElement, v: number) {
      scrollTops.set(this, Math.max(0, v));
    },
  });
});

afterAll(() => {
  for (const [name, d] of saved.reverse()) {
    if (d) Object.defineProperty(HTMLElement.prototype, name, d);
    else delete (HTMLElement.prototype as unknown as Record<string, unknown>)[name];
  }
});

afterEach(cleanup);

/** Draws a grid of `first`; `setItems` and `setLoading` change it as a fresh answer would. */
function mount(first: readonly Film[], loadingFirst = false) {
  let handle: GridHandle | undefined;
  const [items, setItems] = createSignal(first);
  const [loading, setLoading] = createSignal(loadingFirst);
  render(() => (
    <VirtualGrid
      label="Films"
      items={items()}
      key={(f) => f.id}
      name={(f) => f.title}
      aria={(f, i, n) => `${f.title}, ${i + 1} of ${n}`}
      loading={loading()}
      onOpen={() => {}}
      handle={(h) => (handle = h)}
    />
  ));
  const list = screen.getByRole('list', { name: 'Films' });
  const scroller = list.parentElement!;
  const cards = () => within(list).getAllByRole('button');
  const titles = () => cards().map((b) => b.textContent);
  const scrollTo = (top: number) => {
    scroller.scrollTop = top;
    fireEvent.scroll(scroller);
  };
  return { list, scroller, cards, titles, scrollTo, setItems, setLoading, handle: () => handle! };
}

describe('the virtualised library grid (WEB-033)', () => {
  it('draws only the rows on screen and three either side out of 10,000, with the full height to scroll', () => {
    const { list, cards } = mount(films(10_000));
    // Rows 0 to 4 show and 5 to 7 are the overscan: 8 rows of 4.
    expect(cards()).toHaveLength(32);
    expect(list.style.height).toBe(`${2500 * ROW - 12}px`);
    // Each card says its place among all 10,000, and so does its list item.
    expect(cards()[0]!.getAttribute('aria-label')).toBe('Film 1, 1 of 10000');
    const li = cards()[5]!.parentElement!;
    expect(li.getAttribute('aria-setsize')).toBe('10000');
    expect(li.getAttribute('aria-posinset')).toBe('6');
    // Placed by row and column: card 5 is row 1, column 1.
    expect(li.style.top).toBe(`${ROW}px`);
    expect(li.style.left).toContain('100% - 36px');
    expect(li.style.left).toContain('12px');
  });

  it('draws other rows when scrolled, and still no more than a window', () => {
    const { cards, titles, scrollTo } = mount(films(10_000));
    scrollTo(1000 * ROW);
    // Rows 997 to 1007: cards 3988 to 4031, plus card 0, which holds the tab stop.
    expect(cards()).toHaveLength(44 + 1);
    expect(titles()[0]).toBe('Film 1');
    expect(titles()[1]).toBe('Film 3989');
    expect(titles().at(-1)).toBe('Film 4032');
  });

  it('is one tab stop; arrows move by card and by row, and Page Down by a screenful', () => {
    const { cards } = mount(films(10_000));
    expect(cards().filter((c) => c.tabIndex === 0)).toHaveLength(1);
    cards()[0]!.focus();
    fireEvent.keyDown(document.activeElement!, { key: 'ArrowRight' });
    expect(document.activeElement?.textContent).toBe('Film 2');
    fireEvent.keyDown(document.activeElement!, { key: 'ArrowDown' });
    expect(document.activeElement?.textContent).toBe('Film 6');
    // Four whole rows fit in 600: down 16 cards.
    fireEvent.keyDown(document.activeElement!, { key: 'PageDown' });
    expect(document.activeElement?.textContent).toBe('Film 22');
    expect(cards().filter((c) => c.tabIndex === 0).map((c) => c.textContent)).toEqual(['Film 22']);
  });

  it('End scrolls to the last of 10,000 and focuses it; Home goes back to the first', () => {
    const { cards, scroller } = mount(films(10_000));
    cards()[0]!.focus();
    fireEvent.keyDown(document.activeElement!, { key: 'End' });
    expect(document.activeElement?.textContent).toBe('Film 10000');
    expect(document.activeElement?.getAttribute('aria-label')).toBe('Film 10000, 10000 of 10000');
    // Scrolled so the last row's bottom meets the screen's.
    expect(scroller.scrollTop).toBe(2499 * ROW + 110 - 600);
    // Only a window is drawn down there too (rows 2494 to 2499 show, 2491 to 2493 are the overscan), and
    // the first card is gone.
    expect(cards()).toHaveLength(9 * 4);
    expect(cards().some((c) => c.textContent === 'Film 1')).toBe(false);
    fireEvent.keyDown(document.activeElement!, { key: 'Home' });
    expect(document.activeElement?.textContent).toBe('Film 1');
    expect(scroller.scrollTop).toBe(0);
  });

  it('keeps the focused card drawn and focused when a wheel scrolls far away, and the next arrow brings it back', () => {
    const { cards, scrollTo, scroller } = mount(films(10_000));
    cards()[2]!.focus();
    scrollTo(5000 * ROW);
    expect(document.activeElement?.textContent).toBe('Film 3');
    expect(cards()[0]!.textContent).toBe('Film 3');
    fireEvent.keyDown(document.activeElement!, { key: 'ArrowDown' });
    expect(document.activeElement?.textContent).toBe('Film 7');
    // Scrolled back up just enough to show row 1.
    expect(scroller.scrollTop).toBe(ROW);
  });

  it('focuses a card far down from outside, as the A–Z jump does, scrolling to it', () => {
    const { handle, scroller } = mount(films(10_000));
    handle().focus(7321);
    expect(document.activeElement?.getAttribute('aria-label')).toBe('Film 7322, 7322 of 10000');
    const top = scroller.scrollTop;
    expect(Math.floor(7321 / 4) * ROW).toBeGreaterThanOrEqual(top);
    expect(Math.floor(7321 / 4) * ROW + 110).toBeLessThanOrEqual(top + 600);
  });

  it('keeps focus on the same title when the order changes, and moves the tab stop when the title goes', () => {
    const all = films(40);
    const { cards, setItems } = mount(all);
    cards()[1]!.focus();
    setItems([...all].reverse());
    // The same title keeps focus, now 39th, though its element moved down the list.
    expect(document.activeElement?.getAttribute('aria-label')).toBe('Film 2, 39 of 40');
    setItems(all.filter((f) => f.id !== 'f1'));
    expect(cards().filter((c) => c.tabIndex === 0).map((c) => c.textContent)).toEqual(['Film 1']);
  });

  it('says the total is not known yet while pages are still arriving', () => {
    const { list, cards, setLoading } = mount(films(200), true);
    expect(list.getAttribute('aria-busy')).toBe('true');
    expect(cards()[0]!.parentElement!.getAttribute('aria-setsize')).toBe('-1');
    setLoading(false);
    expect(list.getAttribute('aria-busy')).toBeNull();
    expect(cards()[0]!.parentElement!.getAttribute('aria-setsize')).toBe('200');
  });
});
