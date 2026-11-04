import { defineConfig } from 'vite';
import solid from 'vite-plugin-solid';
export default defineConfig({
  plugins: [solid()],
  worker: { format: 'es' },
  build: { target: 'esnext', minify: true },
});
