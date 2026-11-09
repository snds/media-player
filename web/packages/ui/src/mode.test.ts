import { afterEach, describe, expect, it } from 'vitest';
import { applyMode, detectMode, readThemeChoice, resolveTheme, themeKeeper } from './mode';

const media = (...matching: string[]) => (q: string) => ({ matches: matching.includes(q) });

afterEach(() => {
  for (const k of ['form', 'theme', 'motion', 'themeChoice']) delete document.documentElement.dataset[k];
});

describe('detectMode', () => {
  it('defaults to cinema, desktop and full motion', () => {
    expect(detectMode(media())).toEqual({ form: 'desktop', theme: 'cinema', motion: 'full' });
  });
  it('follows the system settings: more contrast is projector', () => {
    expect(detectMode(media('(pointer: coarse)', '(prefers-contrast: more)', '(prefers-reduced-motion: reduce)'))).toEqual({
      form: 'handheld',
      theme: 'projector',
      motion: 'reduced',
    });
  });
  it('a light system is matinee, and more contrast wins over light', () => {
    expect(detectMode(media('(prefers-color-scheme: light)')).theme).toBe('matinee');
    expect(detectMode(media('(prefers-color-scheme: light)', '(prefers-contrast: more)')).theme).toBe('projector');
  });
});

describe('resolveTheme', () => {
  it("a person's choice beats the system", () => {
    expect(resolveTheme('cinema', 'desktop', media('(prefers-color-scheme: light)'))).toBe('cinema');
    expect(resolveTheme('matinee', 'desktop', media('(prefers-contrast: more)'))).toBe('matinee');
    expect(resolveTheme('auto', 'desktop', media('(prefers-color-scheme: light)'))).toBe('matinee');
  });
  it('a TV is never in matinee', () => {
    expect(resolveTheme('matinee', 'tv', media())).toBe('cinema');
    expect(resolveTheme('projector', 'tv', media())).toBe('projector');
  });
  it('reads anything unknown as Automatic', () => {
    expect(readThemeChoice('projector')).toBe('projector');
    expect(readThemeChoice('dark')).toBe('auto');
    expect(readThemeChoice(undefined)).toBe('auto');
  });
});

describe('applyMode', () => {
  it('sets the attributes tokens.css switches on', () => {
    applyMode({ form: 'tv', theme: 'projector', motion: 'reduced' });
    const root = document.documentElement;
    expect(root.getAttribute('data-form')).toBe('tv');
    expect(root.getAttribute('data-theme')).toBe('projector');
    expect(root.getAttribute('data-motion')).toBe('reduced');
  });
  it('keeps TV in cinema even when matinee is asked for', () => {
    expect(applyMode({ form: 'tv', theme: 'matinee' }).theme).toBe('cinema');
    expect(document.documentElement.getAttribute('data-theme')).toBe('cinema');
  });
});

describe('themeKeeper', () => {
  /** A system whose light and contrast settings can change while the app runs. */
  function changingSystem() {
    const on = new Set<string>();
    const listeners = new Map<string, (() => void)[]>();
    return {
      matchMedia: (q: string) => ({
        matches: on.has(q),
        addEventListener: (_type: 'change', fn: () => void) => listeners.set(q, [...(listeners.get(q) ?? []), fn]),
      }),
      set(q: string, matches: boolean) {
        if (matches) on.add(q);
        else on.delete(q);
        for (const fn of listeners.get(q) ?? []) fn();
      },
    };
  }

  it('starts on Automatic and follows the system as it changes', () => {
    const system = changingSystem();
    const root = document.documentElement;
    const keeper = themeKeeper('desktop', root, system.matchMedia);
    expect(root.dataset['theme']).toBe('cinema');
    expect(root.dataset['themeChoice']).toBe('auto');
    system.set('(prefers-color-scheme: light)', true);
    expect(root.dataset['theme']).toBe('matinee');
    system.set('(prefers-contrast: more)', true);
    expect(root.dataset['theme']).toBe('projector');
    expect(keeper.choice).toBe('auto');
  });

  it('holds a chosen mode however the system changes, until Automatic is chosen again', () => {
    const system = changingSystem();
    const root = document.documentElement;
    const keeper = themeKeeper('desktop', root, system.matchMedia);
    expect(keeper.choose('cinema')).toBe('cinema');
    system.set('(prefers-color-scheme: light)', true);
    expect(root.dataset['theme']).toBe('cinema');
    expect(keeper.choose('auto')).toBe('matinee');
    expect(root.dataset['theme']).toBe('matinee');
  });
});
