import { afterEach, describe, expect, it } from 'vitest';
import { applyMode, detectMode } from './mode';

const media = (...matching: string[]) => (q: string) => ({ matches: matching.includes(q) });

afterEach(() => {
  for (const k of ['form', 'theme', 'motion']) delete document.documentElement.dataset[k];
});

describe('detectMode', () => {
  it('defaults to dark, desktop and full motion', () => {
    expect(detectMode(media())).toEqual({ form: 'desktop', theme: 'dark', motion: 'full' });
  });
  it('follows the system settings', () => {
    expect(detectMode(media('(pointer: coarse)', '(prefers-contrast: more)', '(prefers-reduced-motion: reduce)'))).toEqual({
      form: 'handheld',
      theme: 'high-contrast',
      motion: 'reduced',
    });
  });
});

describe('applyMode', () => {
  it('sets the attributes tokens.css switches on', () => {
    applyMode({ form: 'tv', theme: 'high-contrast', motion: 'reduced' });
    const root = document.documentElement;
    expect(root.getAttribute('data-form')).toBe('tv');
    expect(root.getAttribute('data-theme')).toBe('high-contrast');
    expect(root.getAttribute('data-motion')).toBe('reduced');
  });
  it('keeps TV dark even when light is asked for', () => {
    expect(applyMode({ form: 'tv', theme: 'light' }).theme).toBe('dark');
    expect(document.documentElement.getAttribute('data-theme')).toBe('dark');
  });
});
