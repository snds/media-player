import { cleanup, fireEvent, render, screen, within } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal, For, onCleanup, Show } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import { focusStops, ownsArrows, stopBeside } from './dom';
import { startFocus } from './engine';
import { FocusTrap } from './trap';
import { place, TestList } from './test-rows';
import { settle, walkFocus } from './walk';

afterEach(cleanup);

const name = () => {
  const el = document.activeElement;
  return el === document.body ? '<body>' : (el?.getAttribute('aria-label') ?? el?.textContent ?? '');
};

/** Mounts `page` with the engine running, as the app does. */
function withEngine(page: () => import('solid-js').JSX.Element) {
  render(() => {
    onCleanup(startFocus());
    return page();
  });
}

const films = (n: number, prefix = 'Film') => Array.from({ length: n }, (_, i) => `${prefix} ${i + 1}`);

describe('WEB-016: what counts as a stop', () => {
  it('takes controls in reading order and leaves out disabled, hidden, inert and tabindex -1 ones', () => {
    document.body.innerHTML = `
      <button>One</button>
      <button disabled>Off</button>
      <button tabindex="-1">Card</button>
      <div hidden><button>Hidden</button></div>
      <div style="display: none"><button>None</button></div>
      <div aria-hidden="true"><button>Behind</button></div>
      <div inert><button>Inert</button></div>
      <input type="hidden" />
      <a href="/x">Link</a>
      <a>No link</a>
      <input aria-label="Field" />
      <div tabindex="0">Box</div>`;
    expect(focusStops(document.body).map((el) => el.getAttribute('aria-label') ?? el.textContent)).toEqual(['One', 'Link', 'Field', 'Box']);
    const link = screen.getByText('Link');
    expect(stopBeside(document.body, link, true)?.getAttribute('aria-label')).toBe('Field');
    expect(stopBeside(document.body, link, false)?.textContent).toBe('One');
    expect(stopBeside(document.body, screen.getByText('One'), false)).toBeUndefined();
    document.body.innerHTML = '';
  });

  it('leaves the arrows to fields, lists, radio buttons, sliders, video and widgets that use them', () => {
    document.body.innerHTML = `
      <input aria-label="text" /><input type="checkbox" aria-label="check" /><input type="radio" aria-label="radio" />
      <input type="range" aria-label="range" /><textarea aria-label="area"></textarea><select aria-label="select"></select>
      <video aria-label="video"></video><div role="menu"><button aria-label="item">x</button></div>
      <div data-focus-own-arrows><button aria-label="own">x</button></div><button aria-label="plain">x</button>`;
    const owns = (label: string) => ownsArrows(screen.getByLabelText(label));
    expect(['text', 'radio', 'range', 'area', 'select', 'video', 'item', 'own'].filter((l) => !owns(l))).toEqual([]);
    expect(owns('check')).toBe(false);
    expect(owns('plain')).toBe(false);
    document.body.innerHTML = '';
  });
});

describe('WEB-016: arrows on plain controls', () => {
  it('go to the next control with Down and Right and the one before with Up and Left, and stop at the ends', async () => {
    const user = userEvent.setup();
    withEngine(() => (
      <main>
        <button>One</button>
        <p>Words between</p>
        <button>Two</button>
        <button>Three</button>
      </main>
    ));
    screen.getByText('One').focus();
    await user.keyboard('{ArrowDown}');
    expect(name()).toBe('Two');
    await user.keyboard('{ArrowRight}');
    expect(name()).toBe('Three');
    await user.keyboard('{ArrowDown}');
    expect(name()).toBe('Three');
    await user.keyboard('{ArrowUp}{ArrowLeft}');
    expect(name()).toBe('One');
    await user.keyboard('{ArrowUp}');
    expect(name()).toBe('One');
  });

  it('leaves a key alone in a text field, with a modifier, or when the page already handled it', async () => {
    const user = userEvent.setup();
    withEngine(() => (
      <main>
        <input aria-label="Search" />
        <button onKeyDown={(e) => e.key === 'ArrowDown' && e.preventDefault()}>Handled</button>
        <button>Next</button>
      </main>
    ));
    screen.getByLabelText('Search').focus();
    await user.keyboard('{ArrowDown}');
    expect(name()).toBe('Search');
    screen.getByText('Handled').focus();
    await user.keyboard('{ArrowDown}');
    expect(name()).toBe('Handled');
    await user.keyboard('{Shift>}{ArrowRight}{/Shift}');
    expect(name()).toBe('Handled');
    await user.keyboard('{ArrowRight}');
    expect(name()).toBe('Next');
  });

  it('does nothing until the engine runs', async () => {
    const user = userEvent.setup();
    render(() => (
      <main>
        <button>One</button>
        <button>Two</button>
      </main>
    ));
    screen.getByText('One').focus();
    await user.keyboard('{ArrowDown}');
    expect(name()).toBe('One');
  });
});

describe('WEB-016: FocusRow and FocusGrid', () => {
  it('leave a rail at its edge for the control above or below, and come back to the card last used (rule 2)', async () => {
    const user = userEvent.setup();
    withEngine(() => (
      <main>
        <button>Search</button>
        <h2>Next up</h2>
        <TestList label="Next up" items={films(4)} />
        <h2>Recently added</h2>
        <TestList label="Recently added" items={films(4, 'New')} />
        <button>Settings</button>
      </main>
    ));
    screen.getByText('Search').focus();
    await user.keyboard('{ArrowDown}');
    expect(name()).toBe('Film 1');
    await user.keyboard('{ArrowRight}{ArrowRight}');
    expect(name()).toBe('Film 3');
    await user.keyboard('{ArrowDown}');
    await settle();
    expect(name()).toBe('New 1');
    await user.keyboard('{ArrowDown}');
    await settle();
    expect(name()).toBe('Settings');
    await user.keyboard('{ArrowUp}');
    expect(name()).toBe('New 1');
    await user.keyboard('{ArrowUp}');
    await settle();
    expect(name()).toBe('Film 3');
    await user.keyboard('{ArrowUp}');
    expect(name()).toBe('Search');
    // Right at the end of a row with nothing beside it on screen stays put.
    screen.getAllByRole('list').forEach((list, row) => place(list, 0, 100 + row * 200, 800, 150));
    await user.keyboard('{ArrowDown}{End}{ArrowRight}');
    await settle();
    expect(name()).toBe('Film 4');
  });

  it('keep the column the first time focus comes in from above or below (rule 3)', async () => {
    const user = userEvent.setup();
    withEngine(() => (
      <main>
        <TestList label="Top" items={films(4)} />
        <TestList label="Bottom" items={films(4, 'New')} />
      </main>
    ));
    const lists = screen.getAllByRole('list');
    lists.forEach((list, row) => {
      place(list, 0, row * 200, 800, 150);
      within(list).getAllByRole('button').forEach((b, i) => place(b, i * 200, row * 200, 180, 150));
    });
    within(lists[0]!).getByText('Film 3').focus();
    await user.keyboard('{ArrowDown}');
    await settle();
    expect(name()).toBe('New 3');
  });

  it('use Norigin to go sideways to a rail beside it on screen, which reading order would not', async () => {
    const user = userEvent.setup();
    withEngine(() => (
      <main>
        <TestList label="Left" items={films(2)} />
        <button>Below</button>
        <TestList label="Right" items={films(2, 'New')} />
      </main>
    ));
    const [left, right] = screen.getAllByRole('list');
    place(left!, 0, 0, 400, 100);
    place(right!, 500, 0, 400, 100);
    place(screen.getByText('Below'), 0, 300, 100, 40);
    within(left!).getByText('Film 2').focus();
    await user.keyboard('{ArrowRight}');
    await settle();
    expect(name()).toBe('New 1');
    await user.keyboard('{ArrowLeft}');
    await settle();
    expect(name()).toBe('Film 2');
  });

  it('move a grid by line, and leave it from its top and bottom lines', async () => {
    const user = userEvent.setup();
    withEngine(() => (
      <main>
        <button>A–Z</button>
        <TestList label="Films" items={films(7)} columns={3} />
        <button>More</button>
      </main>
    ));
    // Three across: 1 2 3 / 4 5 6 / 7. Film 5 is the last in its column.
    screen.getByText('Film 2').focus();
    await user.keyboard('{ArrowDown}');
    expect(name()).toBe('Film 5');
    await user.keyboard('{ArrowDown}');
    await settle();
    expect(name()).toBe('More');
    await user.keyboard('{ArrowUp}');
    expect(name()).toBe('Film 5');
    await user.keyboard('{ArrowUp}');
    expect(name()).toBe('Film 2');
    await user.keyboard('{ArrowUp}');
    await settle();
    expect(name()).toBe('A–Z');
  });

  it('focus a card a pointer presses, so the D-pad carries on from it', async () => {
    const user = userEvent.setup();
    withEngine(() => <TestList label="Films" items={films(4)} />);
    const card = screen.getByText('Film 3');
    fireEvent.pointerDown(card);
    expect(name()).toBe('Film 3');
    await user.keyboard('{ArrowRight}');
    expect(name()).toBe('Film 4');
  });
});

describe('WEB-016: FocusTrap (rule 4)', () => {
  function Page() {
    const [open, setOpen] = createSignal(false);
    return (
      <main>
        <button onClick={() => setOpen(true)}>Open</button>
        <Show when={open()}>
          <FocusTrap role="dialog" aria-label="Tracks">
            <button>First</button>
            <TestList label="Inside" items={films(2)} />
            <button data-autofocus>Middle</button>
            <button onClick={() => setOpen(false)}>Close</button>
          </FocusTrap>
        </Show>
        <TestList label="Outside" items={films(2, 'Page')} />
        <button>After</button>
      </main>
    );
  }

  it('starts on its autofocus control, keeps Tab, Shift+Tab and the arrows inside, and hands focus back when it goes', async () => {
    const user = userEvent.setup();
    withEngine(() => <Page />);
    const [inside, outside] = [() => screen.getByRole('list', { name: 'Inside' }), () => screen.getByRole('list', { name: 'Outside' })];
    await user.click(screen.getByText('Open'));
    expect(name()).toBe('Middle');
    await user.tab();
    expect(name()).toBe('Close');
    await user.tab();
    expect(name()).toBe('First');
    await user.tab({ shift: true });
    expect(name()).toBe('Close');
    // Down from the last control has nowhere to go inside, and doesn't go out.
    await user.keyboard('{ArrowDown}');
    await settle();
    expect(name()).toBe('Close');
    // Norigin stops at the trap's edge too: a rail outside, to the right on screen, isn't reached.
    place(inside(), 0, 0, 300, 100);
    place(outside(), 400, 0, 300, 100);
    within(inside()).getByText('Film 2').focus();
    await user.keyboard('{ArrowRight}');
    await settle();
    expect(name()).toBe('Film 2');
    await user.keyboard('{ArrowDown}');
    await settle();
    expect(name()).toBe('Middle');
    await user.click(screen.getByText('Close'));
    await settle();
    expect(name()).toBe('Open');
  });
});

describe('WEB-017: focus is never lost', () => {
  it('goes to the card in the same place when the focused one leaves its rail', async () => {
    const [items, setItems] = createSignal(films(5));
    withEngine(() => (
      <main>
        <TestList label="Films" items={items()} />
      </main>
    ));
    screen.getByText('Film 5').focus();
    setItems(films(3));
    await settle();
    expect(name()).toBe('Film 3');
    screen.getByText('Film 2').focus();
    setItems(['Film 1', 'Film 3']);
    await settle();
    expect(name()).toBe('Film 3');
  });

  it('goes to the control that took the place of a removed one, or the one before when it was last', async () => {
    const [rows, setRows] = createSignal(['Brightwater', 'Copper Hill', 'Delta']);
    withEngine(() => (
      <main>
        <h1>Libraries</h1>
        <button>Add a library</button>
        <ul>
          <For each={rows()}>
            {(row) => (
              <li>
                {row} <button>Delete {row}</button>
              </li>
            )}
          </For>
        </ul>
        <button>Done</button>
      </main>
    ));
    screen.getByText('Delete Copper Hill').focus();
    setRows(['Brightwater', 'Delta']);
    await settle();
    expect(name()).toBe('Delete Delta');
    setRows(['Brightwater']);
    await settle();
    expect(name()).toBe('Delete Brightwater');
    setRows([]);
    await settle();
    // The list is empty: the nearest control is around it, after where the list was.
    expect(name()).not.toBe('<body>');
  });

  it("goes to the screen's heading when the whole screen is replaced", async () => {
    const [screenName, setScreen] = createSignal<'home' | 'settings'>('home');
    withEngine(() => (
      <main>
        <Show when={screenName() === 'home'} fallback={<section><h1>Settings</h1><button>Save</button></section>}>
          <section>
            <h1>Home</h1>
            <button>Open settings</button>
          </section>
        </Show>
      </main>
    ));
    screen.getByText('Open settings').focus();
    setScreen('settings');
    await settle();
    expect(name()).toBe('Settings');
    expect(document.activeElement?.tagName).toBe('H1');
  });

  it('moves on from a control that is disabled or hidden while focused', async () => {
    const [off, setOff] = createSignal(false);
    const [gone, setGone] = createSignal(false);
    withEngine(() => (
      <main>
        <button disabled={off()}>Save</button>
        <button hidden={gone()}>Cancel</button>
        <button>Help</button>
      </main>
    ));
    screen.getByText('Save').focus();
    // Browsers differ on whether focus stays on a button disabled under it; jsdom keeps it there, sending
    // no blur. The guard sees the change on the page itself.
    setOff(true);
    await settle();
    expect(name()).toBe('Cancel');
    setGone(true);
    await settle();
    expect(name()).toBe('Help');
  });

  it('leaves focus alone after a click on empty page, when what had it is still there', async () => {
    withEngine(() => (
      <main>
        <button>Save</button>
      </main>
    ));
    screen.getByText('Save').focus();
    (document.activeElement as HTMLElement).blur();
    await settle();
    expect(name()).toBe('<body>');
  });

  it('stays inside an open trap', async () => {
    const [shown, setShown] = createSignal(true);
    withEngine(() => (
      <main>
        <button>Page</button>
        <FocusTrap>
          <h2>Delete it?</h2>
          <Show when={shown()}>
            <button>Delete</button>
          </Show>
          <button>Cancel</button>
        </FocusTrap>
      </main>
    ));
    screen.getByText('Delete').focus();
    setShown(false);
    await settle();
    expect(name()).toBe('Cancel');
  });
});

describe('WEB-017: the walk', () => {
  /** A page where pressing Down on one button takes that button away. */
  function Shaky(props: { rail: boolean }) {
    const [there, setThere] = createSignal(true);
    return (
      <main>
        <h1>Shaky</h1>
        <Show when={props.rail}>
          <TestList label="Films" items={films(3)} />
        </Show>
        <Show when={there()}>
          <button data-focus-own-arrows onKeyDown={(e) => e.key === 'ArrowDown' && setThere(false)}>
            Goes away
          </button>
        </Show>
        <button>Stays</button>
      </main>
    );
  }

  it('presses every arrow from every control and finds focus on something each time', async () => {
    const user = userEvent.setup();
    withEngine(() => <Shaky rail />);
    const result = await walkFocus(user);
    expect(result.lost).toEqual([]);
    // Three cards and two buttons; the one that goes is pressed twice, Up and then Down.
    expect(result.elements).toBe(5);
    expect(result.presses).toBe(18);
  });

  it('reports the press that leaves focus on nothing, as it would without the engine', async () => {
    const user = userEvent.setup();
    // No rail either: a rail starts the engine.
    render(() => <Shaky rail={false} />);
    const result = await walkFocus(user);
    expect(result.lost).toEqual([{ from: '<button> "Goes away"', key: 'ArrowDown', to: '<body>' }]);
  });
});
