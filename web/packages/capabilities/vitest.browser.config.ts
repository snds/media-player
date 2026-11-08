import { defineConfig } from 'vitest/config';

// Kept out of the default run: it needs a Playwright Chromium. See browser-test/probe.browser.test.ts.
export default defineConfig({
  test: {
    name: 'capabilities-browser',
    environment: 'node',
    include: ['browser-test/**/*.browser.test.ts'],
    testTimeout: 60_000,
  },
});
