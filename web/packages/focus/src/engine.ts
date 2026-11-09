// WEB-016 and WEB-017: one focus engine per page, shared by every rail, grid and trap on it, and the "never
// lost" guard (plan 03 §4.4).
//
// Norigin Spatial Navigation (MIT, its framework-free core) does the geometry: when focus leaves a rail or a
// grid at its edge, Norigin picks the rail, grid or trap beside it by where they are on screen, and stops
// at the edge of an open trap. Norigin moves real DOM focus (A10): our layout adapter's focusNode hands the
// move to the rail it chose, which focuses its remembered card. Norigin's own key listener is not used. It
// would take Enter from every button, and the arrows from text fields, lists and the video. The engine
// listens itself, and only for keys nothing else on the page has handled.
//
// What Norigin knows about: rails and grids (as single places, each remembering its card) and traps (as
// boundaries). Everything else on the page, such as the account bar's buttons, is a plain control:
// there, the arrows go to the next or the previous control in reading order (Down and Right forward, Up and
// Left back), inside the open trap if there is one. Up or Down at a rail's edge goes the same way when the
// next thing that way is a plain control, so a button between two rails is never jumped over.
//
// The guard: when the focused element goes (a list refreshed, an item removed, a screen replaced, a button
// disabled), focus goes to its nearest neighbour, never to <body>. Same place in the same rail first; then
// the control that took its place, or the one before it, in the nearest container still on the page; then
// the screen's heading. A click on empty page, which leaves the focused element where it was, is left alone.
import {
  GetBoundingClientRectAdapter,
  ROOT_FOCUS_KEY,
  SpatialNavigationService,
  type FocusableComponent,
} from '@noriginmedia/norigin-spatial-navigation-core';
import { canTakeFocus, focusStops, ownsArrows, stopBeside } from './dom';

export type Direction = 'up' | 'down' | 'left' | 'right';

export const ARROWS: Readonly<Record<string, Direction>> = { ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right' };

/** A rail or grid, as the engine sees it. */
export interface GroupEntry {
  /** The element around its cards (the list). */
  el: HTMLElement;
  /** Focus coming in from outside: the remembered card, or the first time, the one nearest `from` across. */
  enter(from: DOMRect | undefined, direction: Direction | undefined): void;
  /** The card at `index`, or the last if there are fewer now. False when the rail is empty. */
  recover(index: number): boolean;
  /** Which card `node` is, if it is one of this group's. */
  indexOf(node: Element): number | undefined;
}

interface Group extends GroupEntry {
  key: string;
  /** The trap it was registered under with Norigin. */
  parent: string;
}

interface Trap {
  key: string;
  el: HTMLElement;
  parent: string;
}

/** Where focus was, kept so the guard can find its neighbour after it goes. */
interface Last {
  el: HTMLElement;
  /** The element and each of its ancestors, with the siblings each had then. */
  path: { node: Element; prev: Element | null; next: Element | null }[];
  group?: { key: string; index: number };
}

const noop = () => {};

const TRAP_ATTR = 'data-focus-trap';

class FocusEngine {
  readonly service = new SpatialNavigationService();
  private readonly groups = new Map<string, Group>();
  private readonly groupByEl = new WeakMap<Element, Group>();
  private readonly traps: Trap[] = [];
  private readonly trapByEl = new WeakMap<Element, Trap>();
  private readonly registered = new Map<string, string>();
  private nextId = 0;
  private last: Last | undefined;
  /** Set while the engine moves Norigin's idea of focus to match the page, so nothing is focused twice. */
  private quiet = false;
  /** Where a move Norigin is making came from. */
  private pending: { from: DOMRect; direction: Direction } | undefined;
  private observer: MutationObserver | undefined;
  private checkTimer: ReturnType<typeof setTimeout> | undefined;

  constructor(private readonly doc: Document) {
    const focusNode = (key: string) => this.focusNode(key);
    class Adapter extends GetBoundingClientRectAdapter {
      constructor(service: SpatialNavigationService) {
        super(service);
        this.focusNode = (component: FocusableComponent) => focusNode(component.focusKey);
        this.blurNode = noop;
      }
      override addEventListeners(): void {}
      override removeEventListeners(): void {}
    }
    this.service.init({ layoutAdapter: Adapter, shouldFocusDOMNode: true, throttle: 0, focusOnPresetKey: false });
    doc.addEventListener('keydown', this.onKeyDown);
    doc.addEventListener('focusin', this.onFocusIn);
    doc.addEventListener('focusout', this.onFocusOut);
    doc.addEventListener('pointerdown', this.onPointerDown, true);
    const View = doc.defaultView;
    if (View && 'MutationObserver' in View) {
      this.observer = new View.MutationObserver(() => this.scheduleCheck());
      this.observer.observe(doc.documentElement, {
        childList: true,
        subtree: true,
        attributes: true,
        attributeFilter: ['disabled', 'hidden', 'inert', 'aria-hidden', 'tabindex', 'style', 'class'],
      });
    }
  }

  destroy(): void {
    this.doc.removeEventListener('keydown', this.onKeyDown);
    this.doc.removeEventListener('focusin', this.onFocusIn);
    this.doc.removeEventListener('focusout', this.onFocusOut);
    this.doc.removeEventListener('pointerdown', this.onPointerDown, true);
    this.observer?.disconnect();
    if (this.checkTimer !== undefined) clearTimeout(this.checkTimer);
    this.service.destroy();
  }

  // ---- Registration ----------------------------------------------------------------------------------

  addGroup(entry: GroupEntry): () => void {
    const group: Group = { ...entry, key: `focus-group-${++this.nextId}`, parent: ROOT_FOCUS_KEY };
    this.groups.set(group.key, group);
    this.groupByEl.set(entry.el, group);
    return () => {
      this.groups.delete(group.key);
      this.groupByEl.delete(entry.el);
      this.unregister(group.key);
    };
  }

  addTrap(el: HTMLElement): () => void {
    const trap: Trap = { key: `focus-trap-${++this.nextId}`, el, parent: ROOT_FOCUS_KEY };
    el.setAttribute(TRAP_ATTR, '');
    this.traps.push(trap);
    this.trapByEl.set(el, trap);
    return () => {
      const i = this.traps.indexOf(trap);
      if (i >= 0) this.traps.splice(i, 1);
      this.trapByEl.delete(el);
      el.removeAttribute(TRAP_ATTR);
      this.unregister(trap.key);
    };
  }

  /** The trap focus is kept in: the last one opened that is still on the page. */
  scope(): HTMLElement {
    for (let i = this.traps.length - 1; i >= 0; i--) {
      const el = this.traps[i]!.el;
      if (el.isConnected) return el;
    }
    return this.doc.body;
  }

  /** The rail or grid `node` is a card of, if any. */
  groupOf(node: Element): GroupEntry | undefined {
    for (let el: Element | null = node; el; el = el.parentElement) {
      const group = this.groupByEl.get(el);
      if (group) return group.indexOf(node) !== undefined ? group : undefined;
    }
    return undefined;
  }

  private unregister(key: string): void {
    if (!this.registered.has(key)) return;
    this.registered.delete(key);
    this.service.removeFocusable({ focusKey: key });
  }

  /** The trap around `el`, as Norigin knows it. */
  private parentOf(el: Element): string {
    const around = el.parentElement?.closest(`[${TRAP_ATTR}]`);
    return (around && this.trapByEl.get(around)?.key) ?? ROOT_FOCUS_KEY;
  }

  /**
   * Tells Norigin about every rail, grid and trap on the page now, under the trap each is in. Done just
   * before Norigin is asked to move, rather than as each mounts, so the order Solid mounts them in, and
   * Portals, don't matter.
   */
  private syncTree(): void {
    const entries: { key: string; el: HTMLElement; boundary: boolean }[] = [
      ...this.traps.map((t) => ({ key: t.key, el: t.el, boundary: true })),
      ...[...this.groups.values()].map((g) => ({ key: g.key, el: g.el, boundary: false })),
    ];
    for (const { key, el, boundary } of entries) {
      if (!el.isConnected) {
        this.unregister(key);
        continue;
      }
      const parent = this.parentOf(el);
      if (this.registered.get(key) === parent) continue;
      this.unregister(key);
      this.registered.set(key, parent);
      this.service.addFocusable({
        focusKey: key,
        node: el,
        parentFocusKey: parent,
        onEnterPress: noop,
        onEnterRelease: noop,
        onArrowPress: () => true,
        onArrowRelease: noop,
        onFocus: noop,
        onBlur: noop,
        onUpdateFocus: noop,
        onUpdateHasFocusedChild: noop,
        saveLastFocusedChild: boundary,
        trackChildren: false,
        focusable: true,
        isFocusBoundary: boundary,
        autoRestoreFocus: false,
        forceFocus: false,
      });
    }
  }

  // ---- Moving ----------------------------------------------------------------------------------------

  /** Norigin chose `key`: a rail or grid focuses its card; a trap with no rails, its first control. */
  private focusNode(key: string): void {
    if (this.quiet) return;
    const group = this.groups.get(key);
    if (group) return group.enter(this.pending?.from, this.pending?.direction);
    const trap = this.traps.find((t) => t.key === key);
    if (trap) focusStops(trap.el)[0]?.focus();
  }

  /** Focuses `stop`, or, when it is a card, lets its rail choose the card. */
  private enterStop(stop: HTMLElement, from: DOMRect | undefined, direction: Direction | undefined): void {
    const group = this.groupOf(stop);
    if (group) group.enter(from, direction);
    else stop.focus();
  }

  /**
   * An arrow at a rail's or grid's edge. Up and Down go to a plain control next that way in reading order;
   * otherwise Norigin picks the rail beside it on screen; failing that, Up and Down go to whatever is next
   * in reading order. Left and Right stop at a row's ends unless something is beside it.
   */
  async leave(entry: GroupEntry, from: HTMLElement, direction: Direction): Promise<void> {
    const group = this.groupByEl.get(entry.el);
    if (!group) return;
    const scope = this.scope();
    const vertical = direction === 'up' || direction === 'down';
    const forward = direction === 'down' || direction === 'right';
    const rect = from.getBoundingClientRect();
    if (vertical) {
      const next = stopBeside(scope, group.el, forward);
      if (next && !this.groupOf(next)) return next.focus();
    }
    this.syncTree();
    if (this.registered.has(group.key)) {
      this.quiet = true;
      try {
        this.service.setCurrentFocusedKey(group.key, {});
      } finally {
        this.quiet = false;
      }
      this.pending = { from: rect, direction };
      try {
        await this.service.navigateByDirection(direction, {});
      } finally {
        this.pending = undefined;
      }
      if (this.service.getCurrentFocusKey() !== group.key) return;
    }
    // Norigin found nothing. Someone may have moved focus meanwhile; then that stands.
    if (!vertical || this.doc.activeElement !== from) return;
    const next = stopBeside(scope, group.el, forward);
    if (next) this.enterStop(next, rect, direction);
  }

  private readonly onKeyDown = (event: KeyboardEvent): void => {
    if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const direction = ARROWS[event.key];
    if (!direction) return;
    const target = event.target;
    if (!(target instanceof HTMLElement) || target === this.doc.body) return;
    // Rails and grids handle their own keys; a key they let through stays with the page.
    if (this.groupOf(target) || ownsArrows(target)) return;
    const scope = this.scope();
    const next = stopBeside(scope, target, direction === 'down' || direction === 'right');
    if (!next) return;
    event.preventDefault();
    this.enterStop(next, target.getBoundingClientRect(), direction);
  };

  /** A press on a card focuses it, as a click does, so the D-pad carries on from there (Safari doesn't). */
  private readonly onPointerDown = (event: PointerEvent): void => {
    const target = event.target;
    if (!(target instanceof Element)) return;
    for (let el: Element | null = target; el; el = el.parentElement) {
      const group = this.groupByEl.get(el);
      if (!group) continue;
      const card = target.closest<HTMLElement>('button, a[href], [tabindex]');
      if (card && group.el.contains(card) && group.indexOf(card) !== undefined && this.doc.activeElement !== card) card.focus({ preventScroll: true });
      return;
    }
  };

  // ---- The guard -------------------------------------------------------------------------------------

  private readonly onFocusIn = (event: FocusEvent): void => {
    const el = event.target;
    if (!(el instanceof HTMLElement)) return;
    const path: Last['path'] = [];
    for (let node: Element | null = el; node && node !== this.doc.documentElement; node = node.parentElement) {
      path.push({ node, prev: node.previousElementSibling, next: node.nextElementSibling });
    }
    let group: Last['group'];
    for (let node: Element | null = el; node; node = node.parentElement) {
      const g = this.groupByEl.get(node);
      if (!g) continue;
      const index = g.indexOf(el);
      if (index !== undefined) group = { key: g.key, index };
      break;
    }
    this.last = { el, path, ...(group ? { group } : {}) };
  };

  private readonly onFocusOut = (event: FocusEvent): void => {
    if (event.relatedTarget === null) this.scheduleCheck();
  };

  /**
   * Looks again once the page has settled: after a dialog's own hand-back of focus (a microtask) and the
   * screen's own moves, so the guard only steps in when nobody else did.
   */
  private scheduleCheck(): void {
    if (this.checkTimer !== undefined) return;
    this.checkTimer = setTimeout(() => {
      this.checkTimer = undefined;
      this.check();
    }, 0);
  }

  /**
   * Whether focus is on nothing because the element that had it went, or is on one that can't have it any
   * more (disabled or hidden under it, which some browsers leave focused).
   */
  lost(): boolean {
    const active = this.doc.activeElement;
    if (active && active !== this.doc.body && active.isConnected) return !canTakeFocus(active) && active === this.last?.el;
    const last = this.last;
    return !!last && !canTakeFocus(last.el);
  }

  check(): void {
    if (!this.lost()) return;
    this.recover(this.last!);
  }

  private focused(): boolean {
    const active = this.doc.activeElement;
    return !!active && active !== this.doc.body && active.isConnected;
  }

  private recover(last: Last): void {
    const scope = this.scope();
    const group = last.group && this.groups.get(last.group.key);
    if (group && group.el.isConnected && scope.contains(group.el) && group.recover(last.group!.index) && this.focused()) return;
    const go = (stop: HTMLElement | undefined): boolean => {
      if (!stop) return false;
      this.enterStop(stop, undefined, undefined);
      return this.focused();
    };
    // Up through what was around it, to the nearest container still on the page (and in the open trap).
    // There: the control that took its place, else the one before it. A container left with no controls
    // at all is passed by, for the one around it.
    for (let i = 1; i < last.path.length; i++) {
      const container = last.path[i]!.node;
      if (!container.isConnected) continue;
      const top = container === this.doc.body || container.tagName === 'MAIN' || container === scope;
      if (!top && !scope.contains(container)) break;
      const stops = focusStops(container).filter((s) => scope.contains(s));
      const gone = last.path[i - 1]!;
      // `gone` may be the element itself, still on the page but disabled or hidden: its neighbours count.
      const after = gone.next?.isConnected && container.contains(gone.next) ? firstAtOrAfter(stops, gone.next) : undefined;
      const before = gone.prev?.isConnected && container.contains(gone.prev) ? lastAtOrBefore(stops, gone.prev) : undefined;
      if (go(after)) return;
      // At the top of the screen, what replaced it is a new screen: its heading comes before the account
      // bar above it.
      if (top) break;
      if (go(before) || go(stops[0])) return;
    }
    // The whole screen went, or nothing near is left: the screen's heading, so a screen reader says where
    // this is; else the control before where it was; else the first one.
    const heading = scope.querySelector<HTMLElement>('h1') ?? scope.querySelector<HTMLElement>('h2, [role="heading"]');
    if (heading && canTakeFocus(heading)) {
      if (!heading.hasAttribute('tabindex')) heading.tabIndex = -1;
      heading.focus();
      if (this.focused()) return;
    }
    const stops = focusStops(scope);
    for (let i = 1; i < last.path.length; i++) {
      const gone = last.path[i - 1]!;
      if (last.path[i]!.node.isConnected && gone.prev?.isConnected && go(lastAtOrBefore(stops, gone.prev))) return;
    }
    go(stops[0]);
  }
}

function firstAtOrAfter(stops: HTMLElement[], anchor: Element): HTMLElement | undefined {
  return stops.find((s) => anchor === s || anchor.contains(s) || (anchor.compareDocumentPosition(s) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0);
}

function lastAtOrBefore(stops: HTMLElement[], anchor: Element): HTMLElement | undefined {
  for (let i = stops.length - 1; i >= 0; i--) {
    const s = stops[i]!;
    if (anchor === s || anchor.contains(s) || (anchor.compareDocumentPosition(s) & Node.DOCUMENT_POSITION_PRECEDING) !== 0) return s;
  }
  return undefined;
}

let engine: FocusEngine | undefined;
let users = 0;

/**
 * Starts the page's focus engine, or joins the one running. Every rail, grid and trap does this as it
 * mounts, and the app does it once at the start, so arrows and the guard work on every screen. Call the
 * function returned to leave; the engine stops when the last user leaves.
 */
export function useFocusEngine(doc: Document = document): { engine: FocusEngine; release: () => void } {
  if (!engine) engine = new FocusEngine(doc);
  users++;
  const mine = engine;
  let released = false;
  return {
    engine: mine,
    release: () => {
      if (released) return;
      released = true;
      users--;
      if (users === 0 && engine === mine) {
        engine.destroy();
        engine = undefined;
      }
    },
  };
}

/** Starts the focus engine for the app. Returns the way to stop it. */
export function startFocus(doc: Document = document): () => void {
  return useFocusEngine(doc).release;
}

export type { FocusEngine };
