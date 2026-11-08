// Collects every Content-Security-Policy violation in a browser context: the page's own
// `securitypolicyviolation` events, and Chromium's console errors about the policy, which also cover
// what a worker was refused. The server sends the policy with the app (SRV-228); the app must work
// under it with none of these.
import type { BrowserContext, Page } from 'playwright-core';

declare global {
  interface Window {
    __cspViolation?: (text: string) => void;
  }
}

/** Starts watching `context`, before any page in it opens. Returns the list it fills. */
export async function watchCsp(context: BrowserContext): Promise<string[]> {
  const violations: string[] = [];
  await context.exposeFunction('__cspViolation', (text: string) => violations.push(text));
  await context.addInitScript(() => {
    document.addEventListener('securitypolicyviolation', (e) => {
      window.__cspViolation?.(`${e.violatedDirective} refused ${e.blockedURI || '(inline)'} on ${e.documentURI}`);
    });
  });
  const onPage = (page: Page) =>
    page.on('console', (message) => {
      if (/Content Security Policy/i.test(message.text())) violations.push(message.text());
    });
  context.pages().forEach(onPage);
  context.on('page', onPage);
  return violations;
}
