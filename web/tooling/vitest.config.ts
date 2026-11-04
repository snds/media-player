import { defineProject } from 'vitest/config';

export default defineProject({
  test: {
    name: 'tooling',
    environment: 'node',
    include: ['test/**/*.test.ts'],
    // The token flow test copies the workspace and runs a full build.
    testTimeout: 180_000,
  },
});
