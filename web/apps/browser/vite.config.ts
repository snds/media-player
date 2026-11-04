import path from 'node:path';
import solid from 'vite-plugin-solid';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  plugins: [solid()],
  // @ds/tokens is linked from outside web/, so the dev server must be allowed to read it.
  server: { fs: { allow: [path.resolve(import.meta.dirname, '../../..')] } },
  test: { name: 'browser', environment: 'jsdom', include: ['src/**/*.test.{ts,tsx}'] },
});
