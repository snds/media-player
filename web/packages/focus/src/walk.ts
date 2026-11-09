// WEB-017: the "walk" test (plan 03 §5.5). From every element on the screen that can take focus, press
// every direction, and check focus is still on something: never on <body>, never on an element that has
// gone or is hidden. Kept out of the package's main entry, so it's never in the app's download.
import type { UserEvent } from '@testing-library/user-event';
import { canTakeFocus } from './dom';

const DIRECTIONS = ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'] as const;

const FOCUSABLE =
  'a[href], area[href], button, input, select, textarea, summary, iframe, audio[controls], video[controls], [contenteditable=""], [contenteditable="true"], [tabindex]';

export interface WalkStep {
  from: string;
  key: string;
  to: string;
}

export interface WalkResult {
  /** How many elements focus was put on. */
  elements: number;
  /** How many key presses that made. */
  presses: number;
  /** Each press that left focus on nothing. Empty when the walk passed. */
  lost: WalkStep[];
}

/** A short name for an element in a failure message: its tag, role or name, and text. */
export function describe(el: Element | null): string {
  if (!el) return 'nothing';
  if (el === el.ownerDocument.body) return '<body>';
  const name = el.getAttribute('aria-label') ?? el.textContent?.trim().slice(0, 40) ?? '';
  const role = el.getAttribute('role');
  return `<${el.tagName.toLowerCase()}${role ? ` role=${role}` : ''}> "${name}"${el.isConnected ? '' : ' (gone)'}`;
}

/** Lets the engine's moves (Norigin's are promises) and the guard's look (a timer) finish. */
export async function settle(): Promise<void> {
  for (let i = 0; i < 3; i++) await new Promise((resolve) => setTimeout(resolve, 0));
}

/**
 * Walks `root` (the document by default): for each element that can take focus, focuses it and presses
 * each arrow, one at a time from that element, and notes every press after which focus is on nothing.
 */
export async function walkFocus(user: UserEvent, root: ParentNode = document): Promise<WalkResult> {
  const doc = root instanceof Document ? root : (root as Node).ownerDocument!;
  const elements = Array.from(root.querySelectorAll<HTMLElement>(FOCUSABLE)).filter((el) => canTakeFocus(el));
  const lost: WalkStep[] = [];
  let presses = 0;
  let visited = 0;
  for (const el of elements) {
    if (!canTakeFocus(el)) continue;
    visited++;
    for (const key of DIRECTIONS) {
      if (!canTakeFocus(el)) break;
      el.focus();
      if (doc.activeElement !== el) break;
      const from = describe(el);
      await user.keyboard(`{${key}}`);
      await settle();
      presses++;
      const now = doc.activeElement;
      if (!now || now === doc.body || !canTakeFocus(now)) lost.push({ from, key, to: describe(now) });
    }
  }
  return { elements: visited, presses, lost };
}
