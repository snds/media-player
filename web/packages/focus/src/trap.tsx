// WEB-016: FocusTrap, for overlays: dialogs, track panels, Skip intro (plan 03 §4.4, rule 4). While it's on
// the page, focus stays inside: Tab and Shift+Tab go round its controls, the arrows move only among them,
// and Norigin treats it as a boundary. When it goes, focus goes back to where it was before it opened.
//
// The browser app's Dialog is Ark UI's, which already keeps Tab inside and hands focus back; it uses the
// trap only for the arrows (`tab: false, restore: false`).
import { onCleanup, onMount, splitProps, type JSX } from 'solid-js';
import { focusStops } from './dom';
import { useFocusEngine } from './engine';

export interface FocusTrapOptions {
  /** Keep Tab and Shift+Tab inside. Default true. */
  tab?: boolean;
  /** Put focus back where it was when the trap goes, if it's left nowhere. Default true. */
  restore?: boolean;
  /** Move focus in as it opens: to `[data-autofocus]`, or else the first control. Default true. */
  initial?: boolean;
}

/** Keeps focus inside `el()` from mount until cleanup. */
export function createFocusTrap(el: () => HTMLElement | undefined, options: FocusTrapOptions = {}): void {
  const { engine, release } = useFocusEngine();
  const active = document.activeElement;
  const opener = active instanceof HTMLElement && active !== document.body ? active : undefined;
  let node: HTMLElement | undefined;

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== 'Tab' || event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey || !node) return;
    const stops = focusStops(node);
    if (stops.length === 0) return event.preventDefault();
    const first = stops[0]!;
    const last = stops[stops.length - 1]!;
    const now = document.activeElement;
    const inside = !!now && node.contains(now);
    if (event.shiftKey && (!inside || now === first)) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && (!inside || now === last)) {
      event.preventDefault();
      first.focus();
    }
  };

  onMount(() => {
    node = el();
    if (!node) return;
    const remove = engine.addTrap(node);
    if (options.tab !== false) node.addEventListener('keydown', onKeyDown);
    if (options.initial !== false && !node.contains(document.activeElement)) {
      (node.querySelector<HTMLElement>('[data-autofocus]') ?? focusStops(node)[0])?.focus();
    }
    const here = node;
    onCleanup(() => {
      remove();
      here.removeEventListener('keydown', onKeyDown);
      if (options.restore === false) return;
      // Once it has gone: back to the opener, unless the screen has already put focus somewhere.
      queueMicrotask(() => {
        const now = document.activeElement;
        const lost = !now || now === document.body || !now.isConnected || here.contains(now);
        if (lost && opener?.isConnected) opener.focus();
      });
    });
  });
  onCleanup(release);
}

export interface FocusTrapProps extends FocusTrapOptions, Omit<JSX.HTMLAttributes<HTMLDivElement>, 'ref'> {
  children: JSX.Element;
}

/** A <div> that keeps focus inside it while it's on the page. */
export function FocusTrap(props: FocusTrapProps): JSX.Element {
  const [opts, rest] = splitProps(props, ['tab', 'restore', 'initial', 'children']);
  let el: HTMLDivElement | undefined;
  // Read once, as it opens.
  createFocusTrap(() => el, opts);
  return (
    <div {...rest} ref={(node) => (el = node)}>
      {opts.children}
    </div>
  );
}
