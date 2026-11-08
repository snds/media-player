// WEB-018: runs axe-core over the page in jsdom and returns its violations, so a test can expect none.
// Colour contrast can't be measured in jsdom (it draws nothing), so that one rule is left to a real browser
// (WEB-092). Everything else axe checks runs: names, roles, ARIA references, labels, landmarks.
import axe from 'axe-core';

export async function axeViolations(root: Element = document.body): Promise<string[]> {
  const result = await axe.run(root, { rules: { 'color-contrast': { enabled: false } } });
  return result.violations.map((v) => `${v.id}: ${v.help} (${v.nodes.map((n) => n.target.join(' ')).join(', ')})`);
}
