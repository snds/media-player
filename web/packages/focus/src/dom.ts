// WEB-016: what counts as a place focus can go, read from the page. Plain DOM, no Solid and no Norigin, so
// the rules test on their own and the "never lost" guard (WEB-017) and the walk tests share them.

/** Everything that can take focus from Tab, before the checks below. */
const CANDIDATES =
  'a[href], area[href], button, input, select, textarea, summary, iframe, audio[controls], video[controls], [contenteditable=""], [contenteditable="true"], [tabindex]';

/**
 * Hidden from everyone: the `hidden` attribute, `inert`, `aria-hidden="true"`, or `display: none` here or
 * on anything around it, or `visibility: hidden` here. `seen` keeps the answers for the ancestors already
 * looked at, so a page of a few hundred controls costs one style read per element.
 */
export function isHidden(el: Element, seen: Map<Element, boolean> = new Map()): boolean {
  const view = el.ownerDocument.defaultView;
  if (view && view.getComputedStyle(el).visibility === 'hidden') return true;
  const path: Element[] = [];
  let hidden = false;
  for (let node: Element | null = el; node; node = node.parentElement) {
    const known = seen.get(node);
    if (known !== undefined) {
      hidden = known;
      break;
    }
    path.push(node);
    if (
      node.hasAttribute('hidden') ||
      node.hasAttribute('inert') ||
      node.getAttribute('aria-hidden') === 'true' ||
      (view && view.getComputedStyle(node).display === 'none')
    ) {
      hidden = true;
      break;
    }
  }
  for (const node of path) seen.set(node, hidden);
  return hidden;
}

/** An element that still takes focus where it is: on the page, not disabled, and not hidden. */
export function canTakeFocus(el: Element): el is HTMLElement {
  if (!(el instanceof HTMLElement) || !el.isConnected) return false;
  if (el.matches(':disabled')) return false;
  return !isHidden(el);
}

/**
 * The places Tab stops in `root`, in reading order: focusable, not disabled, not hidden, and not taken out
 * of the tab order with `tabindex="-1"`. A rail or grid is one stop, its card with `tabindex="0"`.
 */
export function focusStops(root: ParentNode): HTMLElement[] {
  const seen = new Map<Element, boolean>();
  const out: HTMLElement[] = [];
  for (const el of Array.from(root.querySelectorAll<HTMLElement>(CANDIDATES))) {
    if (el.tabIndex < 0) continue;
    if (el instanceof HTMLInputElement && el.type === 'hidden') continue;
    if (el.matches(':disabled')) continue;
    if (isHidden(el, seen)) continue;
    out.push(el);
  }
  return out;
}

/**
 * The next stop in `root` after everything in `from` (forward), or the last one before it (back). `from`
 * is one control, or a whole rail, whose own cards are skipped.
 */
export function stopBeside(root: ParentNode, from: Element, forward: boolean): HTMLElement | undefined {
  const stops = focusStops(root);
  if (forward) return stops.find((s) => !from.contains(s) && (from.compareDocumentPosition(s) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0);
  for (let i = stops.length - 1; i >= 0; i--) {
    const s = stops[i]!;
    if (from.contains(s) || s.contains(from)) continue;
    if ((from.compareDocumentPosition(s) & Node.DOCUMENT_POSITION_PRECEDING) !== 0) return s;
  }
  return undefined;
}

/** Roles whose own keyboard rules use the arrows: they are left alone. */
const OWN_ARROWS = [
  'slider',
  'spinbutton',
  'listbox',
  'option',
  'menu',
  'menubar',
  'menuitem',
  'menuitemradio',
  'menuitemcheckbox',
  'radiogroup',
  'radio',
  'tablist',
  'tab',
  'tree',
  'treeitem',
  'grid',
  'treegrid',
  'combobox',
].map((role) => `[role="${role}"]`);

const OWN_ARROWS_SELECTOR = [...OWN_ARROWS, '[data-focus-own-arrows]', '[contenteditable=""]', '[contenteditable="true"]'].join(', ');

/** Input types whose arrows mean nothing to the browser, so they can move focus. */
const PLAIN_INPUTS = new Set(['button', 'submit', 'reset', 'checkbox', 'image', 'file', 'color']);

/**
 * Whether the arrows already mean something here: moving the caret in a field, choosing in a list, a radio
 * button or a slider, seeking in a video, or a widget that handles them itself. Those keys are left to it.
 */
export function ownsArrows(el: Element): boolean {
  if (el instanceof HTMLInputElement) return !PLAIN_INPUTS.has(el.type);
  if (el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement || el instanceof HTMLMediaElement) return true;
  return el.closest(OWN_ARROWS_SELECTOR) !== null;
}
