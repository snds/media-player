import { defineProject } from 'vitest/config';

export default defineProject({
  test: { name: 'capabilities', environment: 'node', include: ['src/**/*.test.ts'] },
});
