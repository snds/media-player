// jsdom lays nothing out, so every element reports no size, and Ark UI's focus handling (Zag.js) then takes
// every control for invisible: nothing is tabbable and focus can't go back to a button. This gives each
// element on the page one box unless it, or something around it, is hidden. Only for the ui package's tests;
// a real browser (WEB-092) needs none of it.
import { beforeAll } from 'vitest';

const isHidden = (el: Element | null): boolean => {
  for (let node = el; node; node = node.parentElement) {
    if (node.hasAttribute('hidden') || getComputedStyle(node).display === 'none') return true;
  }
  return false;
};

beforeAll(() => {
  Object.defineProperty(HTMLElement.prototype, 'getClientRects', {
    configurable: true,
    value(this: HTMLElement) {
      if (!this.isConnected || isHidden(this)) return [] as unknown as DOMRectList;
      return [new DOMRect(0, 0, 100, 20)] as unknown as DOMRectList;
    },
  });
});
