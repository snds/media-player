// Small rails and grids for the focus package's tests, built the way the ui package's Rail is: a list of
// buttons with one tab stop.
import { createSignal, For, type JSX } from 'solid-js';
import { createFocusGrid, createFocusRow } from './group';

export interface TestListProps {
  label: string;
  items: readonly string[];
  /** Lay it out as a grid this many across, rather than a row. */
  columns?: number;
}

export function TestList(props: TestListProps): JSX.Element {
  let list: HTMLUListElement | undefined;
  const buttons: HTMLButtonElement[] = [];
  const [active, setActive] = createSignal(0);
  const focus = (i: number) => {
    setActive(i);
    buttons[i]?.focus();
  };
  const options = {
    el: () => list,
    count: () => props.items.length,
    indexOf: (node: Element) => {
      const i = buttons.indexOf(node as HTMLButtonElement);
      return i >= 0 && i < props.items.length ? i : undefined;
    },
    focus,
    active: () => Math.min(active(), Math.max(0, props.items.length - 1)),
    cards: () => buttons,
  };
  // eslint-disable-next-line solid/reactivity
  if (props.columns) createFocusGrid({ ...options, columns: () => props.columns! });
  else createFocusRow(options);
  return (
    <ul aria-label={props.label} ref={(el) => (list = el)}>
      <For each={props.items}>
        {(title, i) => (
          <li>
            <button type="button" ref={(el) => (buttons[i()] = el)} tabIndex={i() === options.active() ? 0 : -1} onFocus={() => setActive(i())}>
              {title}
            </button>
          </li>
        )}
      </For>
    </ul>
  );
}

/** Gives `el` a place on screen, as a browser would lay it out. */
export function place(el: Element, left: number, top: number, width: number, height: number): void {
  Object.defineProperty(el, 'getBoundingClientRect', {
    configurable: true,
    value: () => ({ left, top, width, height, right: left + width, bottom: top + height, x: left, y: top, toJSON: () => ({}) }),
  });
}
