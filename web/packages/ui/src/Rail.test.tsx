import { cleanup, render, screen, within } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Rail, type RailHandle } from './Rail';
import { axeViolations } from './test-axe';

afterEach(cleanup);

interface Film {
  id: string;
  title: string;
  year?: number;
}

const films = (n: number): Film[] => Array.from({ length: n }, (_, i) => ({ id: `f${i}`, title: `Film ${i + 1}`, year: 2000 + i }));

const card = (f: Film, i: number, n: number) => ({ title: f.title, note: f.year ? String(f.year) : undefined, label: `${f.title}, film, ${i + 1} of ${n}` });

function mount(first: readonly Film[], opts: { wrap?: boolean; onOpen?: (f: Film) => void } = {}) {
  let handle: RailHandle | undefined;
  const [items, setItems] = createSignal(first);
  render(() => (
    <main>
      <button type="button">Before</button>
      <Rail label="Recently added" items={items()} card={card} wrap={opts.wrap ?? false} onOpen={opts.onOpen ?? (() => {})} handle={(h) => (handle = h)} />
      <button type="button">After</button>
    </main>
  ));
  const list = screen.getByRole('list', { name: 'Recently added' });
  const cards = () => within(list).getAllByRole('button');
  const focused = () => document.activeElement?.getAttribute('aria-label');
  return { list, cards, focused, setItems, handle: () => handle! };
}

describe('WEB-019: Rail', () => {
  it('passes axe, as a row and wrapped', async () => {
    render(() => (
      <main>
        <Rail label="Next up" items={films(3)} card={card} onOpen={() => {}} />
        <Rail label="Seasons" items={films(4)} card={card} wrap onOpen={() => {}} />
      </main>
    ));
    expect(await axeViolations()).toEqual([]);
  });

  it("is a named list whose cards each say what they are and their place", () => {
    const { list, cards } = mount(films(3));
    expect(list.tagName).toBe('UL');
    expect(cards().map((c) => c.getAttribute('aria-label'))).toEqual(['Film 1, film, 1 of 3', 'Film 2, film, 2 of 3', 'Film 3, film, 3 of 3']);
  });

  it('is one tab stop: Tab enters on the first card and the next Tab leaves the rail', async () => {
    const user = userEvent.setup();
    const { cards, focused } = mount(films(4));
    expect(cards().map((c) => c.tabIndex)).toEqual([0, -1, -1, -1]);
    await user.tab();
    await user.tab();
    expect(focused()).toBe('Film 1, film, 1 of 4');
    await user.tab();
    expect(document.activeElement?.textContent).toBe('After');
  });

  it('moves with Right, Left, Home and End, stops at the ends, and Tab comes back to the card last used', async () => {
    const user = userEvent.setup();
    const { cards, focused } = mount(films(4));
    cards()[0]!.focus();
    await user.keyboard('{ArrowRight}{ArrowRight}');
    expect(focused()).toBe('Film 3, film, 3 of 4');
    await user.keyboard('{End}{ArrowRight}');
    expect(focused()).toBe('Film 4, film, 4 of 4');
    await user.keyboard('{Home}{ArrowLeft}');
    expect(focused()).toBe('Film 1, film, 1 of 4');
    await user.keyboard('{ArrowRight}');
    await user.tab();
    await user.tab({ shift: true });
    expect(focused()).toBe('Film 2, film, 2 of 4');
    expect(cards().map((c) => c.tabIndex)).toEqual([-1, 0, -1, -1]);
  });

  it('leaves a row with Up and Down (WEB-016), but moves a line with them when wrapped', async () => {
    const user = userEvent.setup();
    const row = mount(films(6));
    row.cards()[1]!.focus();
    await user.keyboard('{ArrowDown}');
    expect(document.activeElement?.textContent).toBe('After');
    await user.keyboard('{ArrowUp}');
    // Back on the card it left from, not the first.
    expect(row.focused()).toBe('Film 2, film, 2 of 6');
    await user.keyboard('{ArrowUp}');
    expect(document.activeElement?.textContent).toBe('Before');
    cleanup();

    // Wrapped, three across: the layout puts cards 0–2 on the first line and 3–5 on the second.
    const grid = mount(films(6), { wrap: true });
    grid.cards().forEach((c, i) => Object.defineProperty(c, 'offsetTop', { configurable: true, value: i < 3 ? 0 : 120 }));
    grid.cards()[1]!.focus();
    await user.keyboard('{ArrowDown}');
    expect(grid.focused()).toBe('Film 5, film, 5 of 6');
    // Down on the last line leaves the grid, and Up comes back to the same card.
    await user.keyboard('{ArrowDown}');
    expect(document.activeElement?.textContent).toBe('After');
    await user.keyboard('{ArrowUp}');
    expect(grid.focused()).toBe('Film 5, film, 5 of 6');
    await user.keyboard('{ArrowUp}{ArrowLeft}');
    expect(grid.focused()).toBe('Film 1, film, 1 of 6');
  });

  it('opens a card with Enter, Space or a click', async () => {
    const user = userEvent.setup();
    const opened = vi.fn();
    const { cards } = mount(films(2), { onOpen: opened });
    cards()[1]!.focus();
    await user.keyboard('{Enter}');
    await user.keyboard(' ');
    await user.click(cards()[0]!);
    expect(opened.mock.calls.map(([f]) => (f as Film).id)).toEqual(['f1', 'f1', 'f0']);
  });

  it('keeps the tab stop on a card that is there when the list gets shorter, and updates each place', async () => {
    const { cards, setItems } = mount(films(5));
    cards()[4]!.focus();
    expect(cards()[4]!.tabIndex).toBe(0);
    setItems(films(2));
    expect(cards().map((c) => c.tabIndex)).toEqual([-1, 0]);
    expect(cards()[1]!.getAttribute('aria-label')).toBe('Film 2, film, 2 of 2');
  });

  it('lets the screen move focus to a card, as the A–Z jump does', () => {
    const { handle, focused } = mount(films(5));
    handle().focus(3);
    expect(focused()).toBe('Film 4, film, 4 of 5');
  });

  it('names a card by what it shows when the screen gives no label, with a long title whole and a blank one as "Untitled"', () => {
    const long = 'An Extremely Long Library Name That Goes On '.repeat(4).trim();
    render(() => <Rail label="Libraries" items={[long, '']} card={(name) => ({ title: name })} onOpen={() => {}} />);
    const list = screen.getByRole('list', { name: 'Libraries' });
    expect(within(list).getAllByRole('button').map((c) => c.textContent)).toEqual([long, 'Untitled']);
    expect(within(list).getByRole('button', { name: long })).toBeTruthy();
  });

  it('draws watched and progress marks the screen asks for', () => {
    render(() => (
      <Rail
        label="Continue watching"
        items={films(2)}
        card={(f, i) => ({ title: f.title, note: '38 min left', label: f.title, progress: i === 0 ? 0.5 : undefined, watched: i === 1 })}
        onOpen={() => {}}
      />
    ));
    const [first, second] = within(screen.getByRole('list', { name: 'Continue watching' })).getAllByRole('button');
    expect(first!.querySelector('.ui-poster-card__progress')).not.toBeNull();
    expect(second!.getAttribute('aria-label')).toBe('Film 2, watched');
  });
});
