import { defineProject } from 'vitest/config';

export default defineProject({
  test: { name: 'data', environment: 'node', include: ['src/**/*.test.ts'] },
});
