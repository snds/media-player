import path from 'node:path';
import solid from 'vite-plugin-solid';
import { defineConfig } from 'vitest/config';

// In development Vite serves the app and passes the server's routes through to a server on this computer,
// so the app calls its own origin, as it will when the server serves it. MP_SERVER_URL names another.
const target = process.env['MP_SERVER_URL'] ?? 'http://127.0.0.1:8096';
const proxy = Object.fromEntries(['/api', '/media', '/.well-known'].map((route) => [route, { target }]));

export default defineConfig({
  plugins: [solid()],
  // @ds/tokens is linked from outside web/, so the dev server must be allowed to read it.
  server: { fs: { allow: [path.resolve(import.meta.dirname, '../../..')] }, proxy },
  test: { name: 'browser', environment: 'jsdom', include: ['src/**/*.test.{ts,tsx}'] },
});
