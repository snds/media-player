import { defineConfig } from 'vitest/config';

// Kept out of `pnpm test`: it needs the server binary, an LGPL FFmpeg and a Playwright Chromium. See
// src/browse-to-play.e2e.test.ts.
export default defineConfig({
  test: {
    name: 'e2e',
    environment: 'node',
    include: ['src/**/*.e2e.test.ts'],
    // One server for the whole file, and the tests share it in order.
    fileParallelism: false,
    sequence: { concurrent: false },
    testTimeout: 120_000,
    hookTimeout: 180_000,
  },
});
