import { createRequire } from 'node:module';
import fs from 'node:fs';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { applyMode } from '@web/ui';
import { App } from './App';

const css = fs.readFileSync(createRequire(import.meta.url).resolve('@ds/tokens/tokens.css'), 'utf8');
const read = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

beforeAll(() => {
  const style = document.createElement('style');
  style.textContent = css;
  document.head.append(style);
});

afterEach(cleanup);

describe('hello screen', () => {
  it('shows a heading and the current mode', () => {
    render(() => <App mode={{ form: 'desktop', theme: 'dark', motion: 'full' }} />);
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Hello');
    expect(screen.getByRole('main').textContent).toContain('desktop, dark, full');
  });
});

// jsdom applies the stylesheet's selectors but isn't a browser: no real browser has run this yet.
describe('tokens.css responds to the mode attributes in a DOM', () => {
  it('data-theme changes colours', () => {
    applyMode({ form: 'desktop', theme: 'dark', motion: 'full' });
    const dark = read('--color-surface-base');
    applyMode({ form: 'desktop', theme: 'light', motion: 'full' });
    expect(dark).toBe('#121212');
    expect(read('--color-surface-base')).toBe('#f5f5f5');
  });

  it('data-form changes sizes', () => {
    applyMode({ form: 'handheld', theme: 'dark', motion: 'full' });
    expect(read('--size-type-body')).toBe('1rem');
    applyMode({ form: 'tv', theme: 'dark', motion: 'full' });
    expect(read('--size-type-body')).toBe('1.875rem');
  });

  it('combined attributes beat single ones', () => {
    applyMode({ form: 'tv', theme: 'high-contrast', motion: 'full' });
    expect(read('--focus-ring-width')).toBe('8px');
    applyMode({ form: 'tv', theme: 'dark', motion: 'reduced' });
    expect(read('--motion-rail-distance')).toBe('0px');
  });

  it('light set directly on TV still shows dark values', () => {
    const root = document.documentElement;
    root.dataset['form'] = 'tv';
    root.dataset['theme'] = 'light';
    expect(read('--color-surface-base')).toBe('#121212');
  });
});
