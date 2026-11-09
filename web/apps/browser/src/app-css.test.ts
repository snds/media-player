// What the three looks showed in a real browser (DS-005): the search field and the browser's own radio buttons
// and checkboxes were drawn by Chromium, not by the look. A grey box on Cinema and Projector and a white one on
// Matinee, and blue dots on every look. These hold the rules that draw them with the look's tokens.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, it } from 'vitest';

const css = fs.readFileSync(path.join(path.dirname(fileURLToPath(import.meta.url)), 'app.css'), 'utf8');

/** The declarations of the first rule whose selector list is exactly `selector`. */
function rule(selector: string): Record<string, string> {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replace(/\s+/g, '\\s*');
  const found = new RegExp(`(?:^|\\})\\s*(?:/\\*[^]*?\\*/\\s*)?${escaped}\\s*\\{([^}]*)\\}`, 'm').exec(css);
  if (!found) throw new Error(`No rule for ${selector} in app.css`);
  return Object.fromEntries(
    found[1]!
      .split(';')
      .map((d) => d.trim())
      .filter(Boolean)
      .map((d) => [d.slice(0, d.indexOf(':')).trim(), d.slice(d.indexOf(':') + 1).trim()]),
  );
}

it("draws the search field like the other fields, on the look's own surface, edge and type", () => {
  const field = rule('.app__search-field input');
  expect(field['background']).toBe('var(--surface-3)');
  expect(field['color']).toBe('var(--ink)');
  expect(field['border']).toBe('1px solid var(--border-control)');
  expect(field['border-radius']).toBe('var(--radius-md)');
  expect(field['font']).toBe('var(--type-body)');
  const focus = rule('.app__search-field input:focus-visible');
  expect(focus['outline']).toBe('var(--focus-width) solid var(--focus-ring)');
});

it("gives the browser's own radio buttons and checkboxes the look's accent", () => {
  expect(rule("input[type='radio'],\ninput[type='checkbox']")['accent-color']).toBe('var(--accent)');
});
